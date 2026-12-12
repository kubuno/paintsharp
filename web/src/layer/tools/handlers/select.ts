// Advanced selection tools: single row, single column, polygonal lasso,
// magnetic lasso, quick select and object select.
//
// ─── Attribution ────────────────────────────────────────────────────────────
// Two of the algorithms below are re-implementations, in TypeScript, of code
// from GIMP (Copyright (C) 1995-2025 Spencer Kimball, Peter Mattis and the GIMP
// developers), released under the GNU General Public License version 3 or
// later:
//
//   * the magnetic lasso ports GIMP's "Intelligent Scissors"
//       app/tools/gimpiscissorstool.c          (cost model, link cost, snapping)
//       app/tools/gimptilehandleriscissors.c   (blur + Sobel gradient/cost map)
//     including its OMEGA_G / OMEGA_D weighting, its diagonal weight table, its
//     direction-value table and its "gradient becomes cost through 255 - g" rule.
//     The dynamic-programming sweep of `find_optimal_path()` is replaced by a
//     Dijkstra search over the same cost function - same result, simpler to keep
//     correct in a single-threaded browser.
//
//   * quick select ports the region-growing core of GIMP's bucket fill
//       app/core/gimppickable-contiguous-region.cc
//     (`pixel_difference()`, including the antialiasing ramp, and the seeded
//     contiguous region walk), applied under a brush disc instead of a click.
//
// Kubuno is licensed AGPLv3, which carries the GPLv3 obligations forward; the
// derivation is acknowledged here as the licence requires.
//
// ─── Scope ──────────────────────────────────────────────────────────────────
// Nothing here touches layer pixels: these tools only ever produce a selection
// mask and hand it to `ctx.combineSelection()`, so they push no pixel undo
// entry. Every gesture honours the Photoshop combine modifiers through
// `ctx.selectModeFor()`.
import { registerTool } from './registry'
import type { SelectMode, ToolContext, ToolHandler, ToolPointer } from './types'
import { type Pt, type Box, clamp, rasterisePolygon, type GradientMap, buildGradientMap, LazyCostMap, OMEGA_D, OMEGA_G, leastCostPath, snapToEdge, growRegion } from './selectAlgo'

// ─────────────────────────────────────────────────────────────────────────────
// Shared types & small helpers
// ─────────────────────────────────────────────────────────────────────────────


/** Document-space box of a tool gesture, clamped and integer, x1/y1 exclusive. */
function clampBox(x0: number, y0: number, x1: number, y1: number, w: number, h: number): Box {
  return {
    x0: clamp(Math.floor(Math.min(x0, x1)), 0, w),
    y0: clamp(Math.floor(Math.min(y0, y1)), 0, h),
    x1: clamp(Math.ceil(Math.max(x0, x1)), 0, w),
    y1: clamp(Math.ceil(Math.max(y0, y1)), 0, h),
  }
}

/**
 * Pixels the automatic tools sample. The active layer when it has a texture,
 * else the topmost visible raster layer that does - a tool must degrade rather
 * than throw when the user is sitting on a group or an adjustment layer.
 */
function sampleSource(ctx: ToolContext): Uint8Array | null {
  const active = ctx.activeId ? ctx.readTex(ctx.activeId) : null
  if (active) return active
  const stack = [...ctx.layers]
  while (stack.length > 0) {
    const layer = stack.shift()
    if (!layer) break
    if (layer.children && layer.children.length > 0) { stack.unshift(...layer.children); continue }
    if (!layer.visible) continue
    const px = ctx.readTex(layer.id)
    if (px) return px
  }
  return null
}

/** Screen-space distance between a document point and a pointer sample. */
function screenDist(ctx: ToolContext, a: Pt, p: ToolPointer): number {
  const [ax, ay] = ctx.docToScreen(a.x, a.y)
  return Math.hypot(ax - p.sx, ay - p.sy)
}

/** True when the mask holds at least one non-zero byte. */
function maskIsEmpty(mask: Uint8Array): boolean {
  for (let i = 0; i < mask.length; i++) if (mask[i] !== 0) return false
  return true
}

/**
 * Hands the mask to the editor, or clears the selection when the gesture
 * produced nothing at all in `replace` mode (an empty add/subtract must leave
 * the previous selection alone).
 */
function commitMask(ctx: ToolContext, mask: Uint8Array, mode: SelectMode): void {
  if (maskIsEmpty(mask)) {
    if (mode === 'replace') ctx.setSelection(null)
    return
  }
  ctx.combineSelection(mask, mode)
}

// ─────────────────────────────────────────────────────────────────────────────
// Overlay helpers
//
// The preview callback receives a context already scaled to CSS pixels, so a
// document-space overlay needs the view transform. Three probe points give the
// full affine matrix (zoom, pan AND view rotation) without the tool ever seeing
// the editor's view state.
// ─────────────────────────────────────────────────────────────────────────────

/** Applies the doc→screen affine on top of the overlay's own DPR transform. */
function withDocTransform(ctx: ToolContext, g: CanvasRenderingContext2D, draw: () => void): void {
  const [ox, oy] = ctx.docToScreen(0, 0)
  const [ax, ay] = ctx.docToScreen(1, 0)
  const [bx, by] = ctx.docToScreen(0, 1)
  g.save()
  g.transform(ax - ox, ay - oy, bx - ox, by - oy, ox, oy)
  draw()
  g.restore()
}

interface MaskOverlay { canvas: HTMLCanvasElement; g2d: CanvasRenderingContext2D }

/** Offscreen tint canvas for live mask previews; null outside a DOM (tests). */
function createMaskOverlay(w: number, h: number): MaskOverlay | null {
  if (typeof document === 'undefined') return null
  const canvas = document.createElement('canvas')
  canvas.width = w
  canvas.height = h
  const g2d = canvas.getContext('2d')
  if (!g2d) return null
  return { canvas, g2d }
}

/** Repaints `box` of the tint canvas from the mask (same blue as the editor). */
function paintMaskBox(ov: MaskOverlay, mask: Uint8Array, w: number, box: Box): void {
  const bw = box.x1 - box.x0
  const bh = box.y1 - box.y0
  if (bw <= 0 || bh <= 0) return
  const img = ov.g2d.createImageData(bw, bh)
  const d = img.data
  for (let y = 0; y < bh; y++) {
    const src = (box.y0 + y) * w + box.x0
    const dst = y * bw * 4
    for (let x = 0; x < bw; x++) {
      const v = mask[src + x]
      const o = dst + x * 4
      d[o] = 90; d[o + 1] = 160; d[o + 2] = 255
      d[o + 3] = (v * 150) / 255
    }
  }
  ov.g2d.putImageData(img, box.x0, box.y0)
}

/** Dashed polyline preview shared by both lassos. */
function strokePreviewPath(ctx: ToolContext, g: CanvasRenderingContext2D, pts: Pt[], close: boolean): void {
  if (pts.length === 0) return
  g.beginPath()
  for (let i = 0; i < pts.length; i++) {
    const [sx, sy] = ctx.docToScreen(pts[i].x, pts[i].y)
    if (i === 0) g.moveTo(sx, sy)
    else g.lineTo(sx, sy)
  }
  if (close) g.closePath()
  g.lineWidth = 1
  g.setLineDash([])
  g.strokeStyle = 'rgba(0,0,0,0.65)'
  g.stroke()
  g.setLineDash([4, 3])
  g.strokeStyle = 'rgba(120,190,255,0.95)'
  g.stroke()
  g.setLineDash([])
}

/** Small square handle drawn at a lasso vertex / magnetic anchor. */
function drawAnchor(ctx: ToolContext, g: CanvasRenderingContext2D, p: Pt, first: boolean): void {
  const [sx, sy] = ctx.docToScreen(p.x, p.y)
  const r = first ? 4 : 2.5
  g.beginPath()
  g.rect(Math.round(sx) - r, Math.round(sy) - r, r * 2, r * 2)
  g.fillStyle = first ? 'rgba(120,190,255,0.95)' : 'rgba(255,255,255,0.95)'
  g.fill()
  g.lineWidth = 1
  g.strokeStyle = 'rgba(0,0,0,0.75)'
  g.stroke()
}

// ─────────────────────────────────────────────────────────────────────────────
// Keyboard fallback
//
// `ToolHandler` exposes `onCancel` / `onCommit` / `onDoubleClick`, but the
// editor only dispatches pointer events today. So a path in progress listens for
// Backspace (drop last vertex), Enter (close) and Escape (abort) itself. The
// listener exists only while a path is open and every entry point is idempotent,
// so nothing breaks the day the shell wires those callbacks up.
// ─────────────────────────────────────────────────────────────────────────────

interface KeyActions { backspace(): void; commit(): void; cancel(): void }

let keyActions: KeyActions | null = null
let keyListener: ((e: KeyboardEvent) => void) | null = null

function isTypingTarget(target: EventTarget | null): boolean {
  const el = target as { tagName?: string; isContentEditable?: boolean } | null
  if (!el || typeof el.tagName !== 'string') return false
  const tag = el.tagName.toUpperCase()
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable === true
}

function bindKeys(actions: KeyActions): void {
  keyActions = actions
  if (keyListener || typeof window === 'undefined') return
  keyListener = (e: KeyboardEvent) => {
    const a = keyActions
    if (!a || isTypingTarget(e.target)) return
    if (e.key === 'Backspace' || e.key === 'Delete') { e.preventDefault(); a.backspace() }
    else if (e.key === 'Enter') { e.preventDefault(); a.commit() }
    else if (e.key === 'Escape') { e.preventDefault(); a.cancel() }
  }
  window.addEventListener('keydown', keyListener)
}

function unbindKeys(): void {
  keyActions = null
  if (keyListener && typeof window !== 'undefined') window.removeEventListener('keydown', keyListener)
  keyListener = null
}

// ─────────────────────────────────────────────────────────────────────────────
// 1 & 2 - single row / single column marquee
// ─────────────────────────────────────────────────────────────────────────────

interface BandState { mode: SelectMode; pos: number }

/** One shared implementation; `vertical` picks the column flavour. */
function makeBandTool(vertical: boolean): ToolHandler {
  let state: BandState | null = null

  const bandBox = (ctx: ToolContext, pos: number): Box => vertical
    ? { x0: pos, y0: 0, x1: pos + 1, y1: ctx.docH }
    : { x0: 0, y0: pos, x1: ctx.docW, y1: pos + 1 }

  const preview = (ctx: ToolContext): void => {
    const s = state
    if (!s) { ctx.setPreview(null); return }
    const box = bandBox(ctx, s.pos)
    ctx.setPreview(g => {
      withDocTransform(ctx, g, () => {
        g.fillStyle = 'rgba(90,160,255,0.45)'
        g.fillRect(box.x0, box.y0, box.x1 - box.x0, box.y1 - box.y0)
      })
    })
  }

  const track = (ctx: ToolContext, p: ToolPointer): void => {
    if (!state) return
    const limit = vertical ? ctx.docW : ctx.docH
    state.pos = clamp(Math.floor(vertical ? p.x : p.y), 0, limit - 1)
    ctx.setStatus(`${state.pos}`)
    preview(ctx)
  }

  return {
    cursor: 'crosshair',

    onDown(ctx, p) {
      state = { mode: ctx.selectModeFor(p), pos: 0 }
      track(ctx, p)
    },

    onMove(ctx, p) {
      if (!state) return
      track(ctx, p)
    },

    onUp(ctx, p) {
      const s = state
      state = null
      ctx.setPreview(null)
      ctx.setStatus(null)
      if (!s) return
      const limit = vertical ? ctx.docW : ctx.docH
      const pos = clamp(Math.floor(vertical ? p.x : p.y), 0, limit - 1)
      if (ctx.docW <= 0 || ctx.docH <= 0) return
      // The band is one pixel thick and spans the whole document, exactly like
      // Photoshop's single row / single column marquee.
      const mask = new Uint8Array(ctx.docW * ctx.docH)
      if (vertical) for (let y = 0; y < ctx.docH; y++) mask[y * ctx.docW + pos] = 255
      else mask.fill(255, pos * ctx.docW, (pos + 1) * ctx.docW)
      commitMask(ctx, mask, s.mode)
    },

    onCancel(ctx) {
      state = null
      ctx.setPreview(null)
      ctx.setStatus(null)
    },
  }
}

registerTool('marquee-row', makeBandTool(false))
registerTool('marquee-column', makeBandTool(true))

// ─────────────────────────────────────────────────────────────────────────────
// 3 - polygonal lasso
// ─────────────────────────────────────────────────────────────────────────────

/** Screen-space radius, in px, of the "click the first vertex to close" target. */
const CLOSE_RADIUS_PX = 8

interface PolyState { pts: Pt[]; mode: SelectMode; cursor: Pt }

const polyTool = ((): ToolHandler => {
  let state: PolyState | null = null
  let lastCtx: ToolContext | null = null

  const refresh = (ctx: ToolContext): void => {
    const s = state
    if (!s || s.pts.length === 0) { ctx.setPreview(null); return }
    ctx.setPreview(g => {
      strokePreviewPath(ctx, g, [...s.pts, s.cursor], s.pts.length >= 2)
      for (let i = 0; i < s.pts.length; i++) drawAnchor(ctx, g, s.pts[i], i === 0)
    })
    ctx.setStatus(`${s.pts.length} pts`)
  }

  const reset = (ctx: ToolContext | null): void => {
    state = null
    unbindKeys()
    ctx?.setPreview(null)
    ctx?.setStatus(null)
  }

  const close = (ctx: ToolContext | null): void => {
    const s = state
    if (!ctx || !s) { reset(ctx); return }
    const pts = s.pts
    reset(ctx)
    if (pts.length < 3) return
    commitMask(ctx, rasterisePolygon(pts, ctx.docW, ctx.docH), s.mode)
  }

  return {
    cursor: 'crosshair',

    onDown(ctx, p) {
      lastCtx = ctx
      if (!state) {
        const fresh: PolyState = { mode: ctx.selectModeFor(p), pts: [], cursor: { x: p.x, y: p.y } }
        state = fresh
        bindKeys({
          backspace: () => {
            if (!state) return
            state.pts.pop()
            if (state.pts.length === 0) reset(lastCtx)
            else if (lastCtx) refresh(lastCtx)
          },
          commit: () => close(lastCtx),
          cancel: () => reset(lastCtx),
        })
      }
      const s = state
      if (!s) return
      s.cursor = { x: p.x, y: p.y }
      // Clicking the first vertex closes the polygon (Photoshop behaviour).
      if (s.pts.length >= 3 && screenDist(ctx, s.pts[0], p) <= CLOSE_RADIUS_PX) { close(ctx); return }
      const last = s.pts[s.pts.length - 1]
      if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 0.5) s.pts.push({ x: p.x, y: p.y })
      refresh(ctx)
    },

    onMove(ctx, p) {
      lastCtx = ctx
      if (!state) return
      state.cursor = { x: p.x, y: p.y }
      refresh(ctx)
    },

    onUp(ctx) { lastCtx = ctx },                        // vertices land on down

    onDoubleClick(ctx) { lastCtx = ctx; close(ctx) },

    onCommit(ctx) { lastCtx = ctx; close(ctx) },

    onCancel(ctx) { lastCtx = ctx; reset(ctx) },
  }
})()

registerTool('lasso-poly', polyTool)

// ─────────────────────────────────────────────────────────────────────────────
// 4 - magnetic lasso (GIMP "Intelligent Scissors")
//
// The option bar carries "width", "contrast" and "frequency", but `ToolContext`
// does not (yet) hand tool option VALUES to a handler - so the live tunable is
// the brush size, which maps naturally onto the search width; contrast and
// frequency use the defaults declared in `toolDefs.ts`. The moment the contract
// grows a `values` field these three constants are the only thing to swap.
// ─────────────────────────────────────────────────────────────────────────────

const MAGNETIC_DEFAULT_WIDTH = 10        // px, mirrors `magnetic-width`
const MAGNETIC_DEFAULT_CONTRAST = 10     // %, mirrors `magnetic-contrast`
const MAGNETIC_DEFAULT_FREQUENCY = 57    // mirrors `magnetic-frequency`

interface MagneticState {
  mode: SelectMode
  /** Committed anchors; `segs[i]` is the traced path from anchor i-1 to i. */
  anchors: Pt[]
  segs: Pt[][]
  /** Path from the last anchor to the cursor, recomputed on every move. */
  live: Pt[]
  cursor: Pt
  map: GradientMap | null
  width: number
  /** Distance between two automatic anchors, in document pixels. */
  spacing: number
}

const magneticTool = ((): ToolHandler => {
  let state: MagneticState | null = null
  let lastCtx: ToolContext | null = null

  const fullPath = (s: MagneticState): Pt[] => {
    const pts: Pt[] = []
    for (let i = 0; i < s.anchors.length; i++) {
      if (i === 0) { pts.push(s.anchors[0]); continue }
      const seg = s.segs[i]
      if (seg && seg.length > 0) for (const p of seg) pts.push(p)
      else pts.push(s.anchors[i])
    }
    return pts
  }

  const refresh = (ctx: ToolContext): void => {
    const s = state
    if (!s || s.anchors.length === 0) { ctx.setPreview(null); return }
    const traced = fullPath(s)
    ctx.setPreview(g => {
      strokePreviewPath(ctx, g, [...traced, ...s.live.slice(1)], s.anchors.length >= 2)
      for (let i = 0; i < s.anchors.length; i++) drawAnchor(ctx, g, s.anchors[i], i === 0)
    })
    ctx.setStatus(`${s.anchors.length} pts`)
  }

  const reset = (ctx: ToolContext | null): void => {
    state = null
    unbindKeys()
    ctx?.setPreview(null)
    ctx?.setStatus(null)
  }

  /** Recomputes the wire from the last anchor to the cursor. */
  const retrace = (s: MagneticState): void => {
    const last = s.anchors[s.anchors.length - 1]
    if (!last) { s.live = []; return }
    if (!s.map) { s.live = [last, s.cursor]; return }
    const target = snapToEdge(s.map, s.cursor.x, s.cursor.y, s.width / 2)
    s.live = leastCostPath(s.map, last, target)
  }

  const close = (ctx: ToolContext | null): void => {
    const s = state
    if (!ctx || !s) { reset(ctx); return }
    const anchors = s.anchors
    if (anchors.length >= 3) {
      // Trace the closing segment back to the first anchor as well.
      const last = anchors[anchors.length - 1]
      const closing = s.map ? leastCostPath(s.map, last, anchors[0]) : [last, anchors[0]]
      const pts = [...fullPath(s), ...closing.slice(1, -1)]
      reset(ctx)
      commitMask(ctx, rasterisePolygon(pts, ctx.docW, ctx.docH), s.mode)
      return
    }
    reset(ctx)
  }

  const addAnchor = (s: MagneticState, at: Pt): void => {
    s.anchors.push(at)
    s.segs.push(s.live.length > 1 ? s.live.slice() : [at])
    s.live = [at]
  }

  return {
    cursor: 'crosshair',

    onDown(ctx, p) {
      lastCtx = ctx
      if (!state) {
        const width = clamp(Math.round(ctx.brushSize > 0 ? ctx.brushSize : MAGNETIC_DEFAULT_WIDTH), 2, 64)
        // Higher "frequency" = anchors closer together (Photoshop's meaning).
        const spacing = clamp(Math.round(120 - MAGNETIC_DEFAULT_FREQUENCY), 8, 120)
        const px = sampleSource(ctx)
        // Lazy: the first click costs nothing, tiles land as the wire needs them.
        const map = px && ctx.docW > 0 && ctx.docH > 0
          ? new LazyCostMap(px, ctx.docW, ctx.docH)
          : null
        const fresh: MagneticState = {
          mode: ctx.selectModeFor(p),
          anchors: [], segs: [], live: [],
          cursor: { x: p.x, y: p.y },
          map, width, spacing,
        }
        state = fresh
        bindKeys({
          backspace: () => {
            const s = state
            if (!s) return
            s.anchors.pop()
            s.segs.pop()
            if (s.anchors.length === 0) { reset(lastCtx); return }
            retrace(s)
            if (lastCtx) refresh(lastCtx)
          },
          commit: () => close(lastCtx),
          cancel: () => reset(lastCtx),
        })
        const first = fresh.map
          ? snapToEdge(fresh.map, p.x, p.y, fresh.width / 2)
          : { x: Math.round(p.x), y: Math.round(p.y) }
        fresh.anchors.push(first)
        fresh.segs.push([first])
        fresh.live = [first]
        refresh(ctx)
        return
      }

      const s = state
      if (!s) return
      s.cursor = { x: p.x, y: p.y }
      if (s.anchors.length >= 3 && screenDist(ctx, s.anchors[0], p) <= CLOSE_RADIUS_PX) { close(ctx); return }
      retrace(s)
      const at = s.live.length > 0 ? s.live[s.live.length - 1] : { x: Math.round(p.x), y: Math.round(p.y) }
      addAnchor(s, at)
      refresh(ctx)
    },

    onMove(ctx, p) {
      lastCtx = ctx
      const s = state
      if (!s) return
      if (Math.abs(s.cursor.x - p.x) < 0.5 && Math.abs(s.cursor.y - p.y) < 0.5) return
      s.cursor = { x: p.x, y: p.y }
      retrace(s)
      // Automatic anchors: the wire is frozen once the cursor has travelled far
      // enough from the last anchor, so an old segment never gets recomputed.
      const last = s.anchors[s.anchors.length - 1]
      if (last && Math.hypot(last.x - s.cursor.x, last.y - s.cursor.y) >= s.spacing) {
        addAnchor(s, s.live.length > 0 ? s.live[s.live.length - 1] : { x: Math.round(p.x), y: Math.round(p.y) })
      }
      refresh(ctx)
    },

    onUp(ctx) { lastCtx = ctx },                        // anchors land on down/move

    onDoubleClick(ctx) { lastCtx = ctx; close(ctx) },

    onCommit(ctx) { lastCtx = ctx; close(ctx) },

    onCancel(ctx) { lastCtx = ctx; reset(ctx) },
  }
})()

registerTool('lasso-magnetic', magneticTool)

// ─────────────────────────────────────────────────────────────────────────────
// 5 - quick select
// ─────────────────────────────────────────────────────────────────────────────

/** Colour distance, 0..255, that still belongs to the painted region. */
const QUICK_BASE_TOLERANCE = 30
/** Region growth stays inside this many brush radii around the dab. */
const QUICK_REACH = 6
/** Hard ceiling on pixels visited per dab - bounds a pathological flood. */
const QUICK_MAX_PIXELS = 600_000

interface QuickState {
  mode: SelectMode
  px: Uint8Array
  acc: Uint8Array
  overlay: MaskOverlay | null
  radius: number
  last: Pt | null
  dirty: Box | null
}

const quickSelectTool = ((): ToolHandler => {
  let state: QuickState | null = null

  const refresh = (ctx: ToolContext): void => {
    const s = state
    if (!s) { ctx.setPreview(null); return }
    const ov = s.overlay
    if (!ov) return
    if (s.dirty) { paintMaskBox(ov, s.acc, ctx.docW, s.dirty); s.dirty = null }
    ctx.setPreview(g => {
      withDocTransform(ctx, g, () => {
        g.imageSmoothingEnabled = false
        g.drawImage(ov.canvas, 0, 0)
      })
    })
  }

  /** One brush dab: seed under the disc, then grow to neighbouring colours. */
  const dab = (ctx: ToolContext, at: Pt): void => {
    const s = state
    if (!s) return
    const w = ctx.docW
    const h = ctx.docH
    const r = s.radius
    const cx = at.x
    const cy = at.y

    // Seeds = the pixels under the brush; reference colour = their mean, so the
    // region follows what the user actually painted over.
    const seeds: number[] = []
    let sr = 0, sg = 0, sb = 0, sa = 0
    const dx0 = clamp(Math.floor(cx - r), 0, w)
    const dy0 = clamp(Math.floor(cy - r), 0, h)
    const dx1 = clamp(Math.ceil(cx + r) + 1, 0, w)
    const dy1 = clamp(Math.ceil(cy + r) + 1, 0, h)
    for (let y = dy0; y < dy1; y++) {
      for (let x = dx0; x < dx1; x++) {
        if (Math.hypot(x + 0.5 - cx, y + 0.5 - cy) > r) continue
        const i = y * w + x
        seeds.push(i)
        sr += s.px[i * 4]; sg += s.px[i * 4 + 1]; sb += s.px[i * 4 + 2]; sa += s.px[i * 4 + 3]
      }
    }
    if (seeds.length === 0) return
    const ref = new Int32Array(4)
    ref[0] = Math.round(sr / seeds.length)
    ref[1] = Math.round(sg / seeds.length)
    ref[2] = Math.round(sb / seeds.length)
    ref[3] = Math.round(sa / seeds.length)

    // Local contrast widens the tolerance a little on noisy material.
    let dev = 0
    for (const i of seeds) {
      const o = i * 4
      dev += Math.max(
        Math.abs(s.px[o] - ref[0]),
        Math.abs(s.px[o + 1] - ref[1]),
        Math.abs(s.px[o + 2] - ref[2]),
      )
    }
    dev /= seeds.length
    const threshold = clamp(QUICK_BASE_TOLERANCE + dev, 8, 96)

    const reach = Math.round(r * QUICK_REACH + 24)
    const box = clampBox(cx - reach, cy - reach, cx + reach, cy + reach, w, h)
    growRegion(s.px, w, h, seeds, ref, threshold, box, s.acc, QUICK_MAX_PIXELS)
    s.dirty = s.dirty
      ? { x0: Math.min(s.dirty.x0, box.x0), y0: Math.min(s.dirty.y0, box.y0), x1: Math.max(s.dirty.x1, box.x1), y1: Math.max(s.dirty.y1, box.y1) }
      : box
  }

  /** Dabs along the segment so a fast drag leaves no gap. */
  const stroke = (ctx: ToolContext, to: Pt): void => {
    const s = state
    if (!s) return
    const from = s.last ?? to
    const dist = Math.hypot(to.x - from.x, to.y - from.y)
    const step = Math.max(1, s.radius * 0.75)
    const n = Math.min(256, Math.max(1, Math.ceil(dist / step)))
    for (let i = 1; i <= n; i++) {
      const t = i / n
      dab(ctx, { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t })
    }
    s.last = to
  }

  const finish = (ctx: ToolContext, commit: boolean): void => {
    const s = state
    state = null
    ctx.setPreview(null)
    ctx.setStatus(null)
    if (!s || !commit) return
    commitMask(ctx, s.acc, s.mode)
  }

  return {
    cursor: 'brush-outline',

    onDown(ctx, p) {
      const px = sampleSource(ctx)
      if (!px || ctx.docW <= 0 || ctx.docH <= 0) { state = null; return }
      state = {
        mode: ctx.selectModeFor(p),
        px,
        acc: new Uint8Array(ctx.docW * ctx.docH),
        overlay: createMaskOverlay(ctx.docW, ctx.docH),
        radius: Math.max(1, (ctx.brushSize > 0 ? ctx.brushSize : 30) / 2),
        last: null,
        dirty: null,
      }
      stroke(ctx, { x: p.x, y: p.y })
      refresh(ctx)
    },

    onMove(ctx, p) {
      if (!state) return
      stroke(ctx, { x: p.x, y: p.y })
      refresh(ctx)
    },

    onUp(ctx, p) {
      if (!state) return
      stroke(ctx, { x: p.x, y: p.y })
      finish(ctx, true)
    },

    onCancel(ctx) { finish(ctx, false) },
  }
})()

registerTool('quick-select', quickSelectTool)

// ─────────────────────────────────────────────────────────────────────────────
// 6 - object select
//
// HONEST DISCLAIMER: this is NOT semantic segmentation. There is no model here
// and nothing understands what a "subject" is. What the tool does is classical
// and predictable:
//
//   1. grow a BACKGROUND region inwards from the border ring of the marquee,
//      following colour continuity (GIMP's contiguous-region rule) and stopping
//      wherever the Sobel gradient says an edge crosses;
//   2. everything the background failed to reach is declared the subject, which
//      fills interior holes for free;
//   3. a 3×3 open/close removes speckles and a light blur softens the rim.
//
// It isolates a well-contrasted object on a reasonably uniform background. It
// will happily fail on a cluttered one, and it then falls back to the plain
// rectangle rather than returning nonsense.
// ─────────────────────────────────────────────────────────────────────────────

/** Pixels above this share of the marquee mean "background growth escaped". */
const OBJECT_MAX_SUBJECT_RATIO = 0.985
const OBJECT_MAX_PIXELS = 4_000_000

interface ObjectState { mode: SelectMode; start: Pt; cur: Pt }

/** 3×3 min (erode) or max (dilate) on a local byte mask. */
function morph(src: Uint8Array, w: number, h: number, grow: boolean): Uint8Array {
  const out = new Uint8Array(src.length)
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let v = src[y * w + x]
      for (let dy = -1; dy <= 1; dy++) {
        const ny = y + dy
        if (ny < 0 || ny >= h) continue
        for (let dx = -1; dx <= 1; dx++) {
          const nx = x + dx
          if (nx < 0 || nx >= w) continue
          const s = src[ny * w + nx]
          v = grow ? Math.max(v, s) : Math.min(v, s)
        }
      }
      out[y * w + x] = v
    }
  }
  return out
}

/** 3×3 box blur - turns the binary subject edge into a one-pixel soft rim. */
function soften(src: Uint8Array, w: number, h: number): Uint8Array {
  const out = new Uint8Array(src.length)
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let sum = 0
      let n = 0
      for (let dy = -1; dy <= 1; dy++) {
        const ny = y + dy
        if (ny < 0 || ny >= h) continue
        for (let dx = -1; dx <= 1; dx++) {
          const nx = x + dx
          if (nx < 0 || nx >= w) continue
          sum += src[ny * w + nx]
          n++
        }
      }
      out[y * w + x] = n > 0 ? Math.round(sum / n) : src[y * w + x]
    }
  }
  return out
}

/**
 * Segments `box` into subject / background. Exported for the test bench; the
 * returned mask is document-sized. `null` means "no usable subject found".
 */
export function segmentObject(px: Uint8Array, w: number, h: number, box: Box): Uint8Array | null {
  const bw = box.x1 - box.x0
  const bh = box.y1 - box.y0
  if (bw < 4 || bh < 4 || bw * bh > OBJECT_MAX_PIXELS) return null

  const map = buildGradientMap(px, w, h, box)

  // ── Border statistics: what the background looks like, and how busy it is ──
  const ring: number[] = []
  for (let x = 0; x < bw; x++) { ring.push(x); ring.push((bh - 1) * bw + x) }
  for (let y = 1; y < bh - 1; y++) { ring.push(y * bw); ring.push(y * bw + bw - 1) }

  let mr = 0, mg = 0, mb = 0, mgrad = 0
  for (const local of ring) {
    const lx = local % bw
    const ly = (local - lx) / bw
    const o = ((box.y0 + ly) * w + box.x0 + lx) * 4
    mr += px[o]; mg += px[o + 1]; mb += px[o + 2]
    mgrad += map.grad[local]
  }
  const n = ring.length
  mr /= n; mg /= n; mb /= n; mgrad /= n

  let variance = 0
  for (const local of ring) {
    const lx = local % bw
    const ly = (local - lx) / bw
    const o = ((box.y0 + ly) * w + box.x0 + lx) * 4
    const d = Math.max(Math.abs(px[o] - mr), Math.abs(px[o + 1] - mg), Math.abs(px[o + 2] - mb))
    variance += d * d
  }
  const sigma = Math.sqrt(variance / n)

  // Adaptive thresholds - deliberately generous on colour, strict on edges.
  const globalTol = clamp(3 * sigma + 20, 24, 110)
  const localTol = clamp(sigma + 10, 10, 48)
  const gradTol = clamp(mgrad * 2 + 30, 30, 170)

  // ── Background flood from the border ring (explicit stack, bounded) ───────
  const bg = new Uint8Array(bw * bh)
  const stack: number[] = []
  for (const local of ring) {
    if (bg[local]) continue
    bg[local] = 1
    stack.push(local)
  }
  const colourAt = (local: number, c: number): number => {
    const lx = local % bw
    const ly = (local - lx) / bw
    return px[((box.y0 + ly) * w + box.x0 + lx) * 4 + c]
  }
  let guard = bw * bh + 8
  while (stack.length > 0 && guard-- > 0) {
    const cur = stack.pop()
    if (cur === undefined) break
    const cr = colourAt(cur, 0), cg = colourAt(cur, 1), cb = colourAt(cur, 2)
    const lx = cur % bw
    const ly = (cur - lx) / bw
    const push = (nx: number, ny: number): void => {
      if (nx < 0 || ny < 0 || nx >= bw || ny >= bh) return
      const nl = ny * bw + nx
      if (bg[nl]) return
      if (map.grad[nl] >= gradTol) return                             // an edge: stop
      const nr = colourAt(nl, 0), ng = colourAt(nl, 1), nb = colourAt(nl, 2)
      const local = Math.max(Math.abs(nr - cr), Math.abs(ng - cg), Math.abs(nb - cb))
      if (local > localTol) return                                    // colour break
      const global = Math.max(Math.abs(nr - mr), Math.abs(ng - mg), Math.abs(nb - mb))
      if (global > globalTol) return                                  // drifted away
      bg[nl] = 1
      stack.push(nl)
    }
    push(lx - 1, ly); push(lx + 1, ly); push(lx, ly - 1); push(lx, ly + 1)
  }

  // ── Subject = whatever the background never reached ──────────────────────
  // Annotated: `morph`/`soften` return a plain `Uint8Array`, which TS 6 keeps
  // distinct from the `Uint8Array<ArrayBuffer>` a constructor call infers.
  let subject: Uint8Array = new Uint8Array(bw * bh)
  let count = 0
  for (let i = 0; i < subject.length; i++) if (!bg[i]) { subject[i] = 255; count++ }
  const area = bw * bh
  if (count === 0 || count / area > OBJECT_MAX_SUBJECT_RATIO) return null

  // ── Collar refinement ────────────────────────────────────────────────────
  // The flood halts one or two pixels short of the object because the Sobel
  // halo around an edge is wider than the edge itself, so the raw subject wears
  // a collar of background-coloured pixels. Reclassify by nearest mean colour:
  // the subject's own colour is measured on its eroded core, which the collar
  // cannot reach.
  const core = morph(morph(subject, bw, bh, false), bw, bh, false)
  let cr = 0, cg = 0, cb = 0, cn = 0
  for (let i = 0; i < core.length; i++) {
    if (!core[i]) continue
    const lx = i % bw
    const ly = (i - lx) / bw
    const o = ((box.y0 + ly) * w + box.x0 + lx) * 4
    cr += px[o]; cg += px[o + 1]; cb += px[o + 2]; cn++
  }
  if (cn >= 16) {
    cr /= cn; cg /= cn; cb /= cn
    // Only worth doing when subject and background actually differ in colour.
    const separation = Math.max(Math.abs(cr - mr), Math.abs(cg - mg), Math.abs(cb - mb))
    if (separation > 24) {
      count = 0
      for (let i = 0; i < subject.length; i++) {
        if (!subject[i]) continue
        const lx = i % bw
        const ly = (i - lx) / bw
        const o = ((box.y0 + ly) * w + box.x0 + lx) * 4
        const dSub = Math.hypot(px[o] - cr, px[o + 1] - cg, px[o + 2] - cb)
        const dBg = Math.hypot(px[o] - mr, px[o + 1] - mg, px[o + 2] - mb)
        if (dBg < dSub) subject[i] = 0
        else count++
      }
      if (count === 0) return null
    }
  }

  subject = morph(morph(subject, bw, bh, false), bw, bh, true)        // open: kill speckles
  subject = morph(morph(subject, bw, bh, true), bw, bh, false)        // close: fill pinholes
  subject = soften(subject, bw, bh)

  let kept = 0
  const mask = new Uint8Array(w * h)
  for (let y = 0; y < bh; y++) {
    for (let x = 0; x < bw; x++) {
      const v = subject[y * bw + x]
      if (v === 0) continue
      mask[(box.y0 + y) * w + box.x0 + x] = v
      kept++
    }
  }
  return kept > 0 ? mask : null
}

const objectSelectTool = ((): ToolHandler => {
  let state: ObjectState | null = null

  const refresh = (ctx: ToolContext): void => {
    const s = state
    if (!s) { ctx.setPreview(null); return }
    ctx.setPreview(g => {
      withDocTransform(ctx, g, () => {
        g.fillStyle = 'rgba(90,160,255,0.14)'
        g.fillRect(Math.min(s.start.x, s.cur.x), Math.min(s.start.y, s.cur.y),
          Math.abs(s.cur.x - s.start.x), Math.abs(s.cur.y - s.start.y))
      })
      const [ax, ay] = ctx.docToScreen(s.start.x, s.start.y)
      const [bx, by] = ctx.docToScreen(s.cur.x, s.cur.y)
      g.beginPath()
      g.rect(Math.min(ax, bx), Math.min(ay, by), Math.abs(bx - ax), Math.abs(by - ay))
      g.lineWidth = 1
      g.strokeStyle = 'rgba(0,0,0,0.65)'
      g.stroke()
      g.setLineDash([4, 3])
      g.strokeStyle = 'rgba(120,190,255,0.95)'
      g.stroke()
      g.setLineDash([])
    })
    ctx.setStatus(`${Math.round(Math.abs(s.cur.x - s.start.x))} × ${Math.round(Math.abs(s.cur.y - s.start.y))}`)
  }

  return {
    cursor: 'crosshair',

    onDown(ctx, p) {
      state = { mode: ctx.selectModeFor(p), start: { x: p.x, y: p.y }, cur: { x: p.x, y: p.y } }
      refresh(ctx)
    },

    onMove(ctx, p) {
      if (!state) return
      state.cur = { x: p.x, y: p.y }
      refresh(ctx)
    },

    onUp(ctx, p) {
      const s = state
      state = null
      ctx.setPreview(null)
      ctx.setStatus(null)
      if (!s) return
      const box = clampBox(s.start.x, s.start.y, p.x, p.y, ctx.docW, ctx.docH)
      if (box.x1 - box.x0 < 1 || box.y1 - box.y0 < 1) return
      const px = sampleSource(ctx)
      const subject = px ? segmentObject(px, ctx.docW, ctx.docH, box) : null
      if (subject) { commitMask(ctx, subject, s.mode); return }
      // Honest fallback: no subject could be isolated, keep the marquee.
      const mask = new Uint8Array(ctx.docW * ctx.docH)
      for (let y = box.y0; y < box.y1; y++) mask.fill(255, y * ctx.docW + box.x0, y * ctx.docW + box.x1)
      commitMask(ctx, mask, s.mode)
    },

    onCancel(ctx) {
      state = null
      ctx.setPreview(null)
      ctx.setStatus(null)
    },
  }
})()

registerTool('object-select', objectSelectTool)
