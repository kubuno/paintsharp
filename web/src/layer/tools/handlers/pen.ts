// Pen family (F15) and path-selection family (F17) of the Layer editor.
//
// The eight tools registered here - `pen`, `pen-free`, `pen-curvature`,
// `anchor-add`, `anchor-remove`, `anchor-convert`, `path-select` and
// `direct-select` - all drive ONE path model that lives in this module. Nothing
// about it leaks into the editor: paths are pure data, every pixel of feedback
// goes through `ctx.setPreview`, and no tool here ever writes a layer texture or
// pushes a pixel history entry.
//
// ── Attribution ─────────────────────────────────────────────────────────────
// The path model (anchors carrying two control handles, De Casteljau insertion
// that leaves the curve untouched, symmetric handle mirroring, anchor deletion
// that drops an anchor together with its two handles, the EDGE "collapse the
// handles onto the anchor" conversion) is a TypeScript re-implementation of
// GIMP's vector core:
//   app/path/gimpanchor.h, app/path/gimpstroke.c,
//   app/path/gimpbezierstroke.c, app/tools/gimppathtool.c
// GIMP is Copyright (C) 1995-2025 Spencer Kimball, Peter Mattis and the GIMP
// developers, and is licensed under the GNU General Public License version 3 or
// later. Kubuno is licensed under the GNU Affero General Public License version
// 3 or later, which is compatible with that origin.
//
// One deliberate difference: GIMP keeps handles as separate `GimpAnchor`s of
// type CONTROL inside a single flat list ordered "handle, anchor, handle, …",
// which forces a lot of list walking. We fold both handles into the anchor
// record. The geometry is identical; only the bookkeeping is simpler.
//
// The free-hand pen fits the captured polyline with the classic least-squares
// cubic fitting algorithm of Philip J. Schneider, "An Algorithm for
// Automatically Fitting Digitized Curves", Graphics Gems (1990) - a real curve
// fit, not a polyline simplification.
import { registerTool } from './registry'
import type { ToolContext, ToolHandler, ToolPointer } from './types'

// Path model + geometry live in ./penPath (re-exported so this module keeps its surface).
export * from './penPath'
import { type Vec, type Anchor, type Path, type PointRef, makeAnchor, makePath, segmentCount, segmentEnds, segmentCubic, dist2, dist, sub, add, nearestOnPath, pathContains, insertAnchor, removeAnchor, moveAnchor, moveHandle, isEdgeAnchor, smoothTangents, toggleAnchorKind, fitCurve, pathFromCubics, rasterizePathsToMask } from './penPath'

/**
 * Push the current paths into the editor's selection. Kept here so the future
 * "path → selection" command has a single, tested entry point.
 */
export function applyPathsAsSelection(ctx: ToolContext, mode: 'replace' | 'add' | 'sub' | 'intersect' = 'replace'): void {
  const mask = rasterizePathsToMask(state.paths, ctx.docW, ctx.docH)
  if (mode === 'replace') ctx.setSelection(mask)
  else ctx.combineSelection(mask, mode)
}

// ═══════════════════════════════════════════════════════════════════════════
//  Shared tool state
// ═══════════════════════════════════════════════════════════════════════════

type DragKind =
  | 'pen-handle' // pulling the handles of the anchor just dropped
  | 'anchor' // moving one or several anchors
  | 'handle' // moving a single control handle
  | 'path' // moving whole paths
  | 'free' // free-hand capture
  | 'pull' // anchor-convert: pulling handles out of a corner

interface Drag {
  kind: DragKind
  /** Where the gesture started, document space. */
  origin: Vec
  /** Last pointer position, document space. */
  last: Vec
  /** Point being dragged, for the single-point kinds. */
  ref?: PointRef
  /** True once the pointer travelled more than the click slop. */
  moved: boolean
}

interface PenState {
  paths: Path[]
  /** Index of the path tools act on, or -1. */
  active: number
  /** True while `pen` / `pen-curvature` are still extending `active`. */
  drawing: boolean
  sel: PointRef[]
  drag: Drag | null
  /** Latest pointer position, for the rubber band. */
  hover: Vec | null
  /** Raw capture of the free-hand pen. */
  raw: Vec[]
}

const state: PenState = {
  paths: [],
  active: -1,
  drawing: false,
  sel: [],
  drag: null,
  hover: null,
  raw: [],
}

/** Options the tool-options bar can push in (it owns no reference to us). */
const options = {
  /** Free-hand fitting tolerance, document pixels. */
  fitTolerance: 2,
  /** Draw the rubber band between the last anchor and the cursor. */
  rubberBand: true,
  /** Show handles in `direct-select`. */
  showHandles: true,
}

export function setPathToolOptions(patch: Partial<typeof options>): void {
  Object.assign(options, patch)
}

/** Read-only view of the paths, for tests and for future commands. */
export const getPaths = (): readonly Path[] => state.paths

/** Drop every path and every transient bit of state. */
export function resetPaths(): void {
  state.paths = []
  state.active = -1
  state.drawing = false
  state.sel = []
  state.drag = null
  state.hover = null
  state.raw = []
}

/** Test seam: install a known path set. */
export function setPaths(paths: Path[], active = paths.length ? 0 : -1): void {
  state.paths = paths
  state.active = active
  state.drawing = false
  state.sel = []
  state.drag = null
}

const activePath = (): Path | null => state.paths[state.active] ?? null

function startPath(): Path {
  const p = makePath([], false)
  state.paths.push(p)
  state.active = state.paths.length - 1
  state.drawing = true
  return p
}

/** Remove paths left without a usable anchor after an edition. */
function pruneEmptyPaths(): void {
  for (let i = state.paths.length - 1; i >= 0; i--) {
    if (state.paths[i].anchors.length === 0) {
      state.paths.splice(i, 1)
      state.sel = state.sel.filter(r => r.path !== i).map(r => (r.path > i ? { ...r, path: r.path - 1 } : r))
      if (state.active === i) state.active = -1
      else if (state.active > i) state.active--
    }
  }
  if (state.active >= state.paths.length) state.active = state.paths.length - 1
}

// ── Selection helpers ───────────────────────────────────────────────────────

const sameRef = (a: PointRef, b: PointRef): boolean =>
  a.path === b.path && a.anchor === b.anchor && a.part === b.part

const isSelected = (ref: PointRef): boolean => state.sel.some(r => sameRef(r, ref))

function selectOnly(refs: PointRef[]): void {
  state.sel = refs
}

function toggleSelected(ref: PointRef): void {
  if (isSelected(ref)) state.sel = state.sel.filter(r => !sameRef(r, ref))
  else state.sel = [...state.sel, ref]
}

const anchorRefsOf = (pathIndex: number): PointRef[] => {
  const p = state.paths[pathIndex]
  if (!p) return []
  return p.anchors.map((_, i) => ({ path: pathIndex, anchor: i, part: 'anchor' as const }))
}

/** True when a path has at least one selected point (drives handle display). */
const pathHasSelection = (pathIndex: number): boolean => state.sel.some(r => r.path === pathIndex)

// ── Hit testing ─────────────────────────────────────────────────────────────

/** Hit radius in document units, so the grab area stays constant on screen. */
const hitRadius = (ctx: ToolContext): number => 7 / Math.max(0.05, ctx.zoom)

/** Closest anchor within `r`, with its distance (topmost path wins a tie). */
function findAnchorAt(pt: Vec, r: number): { ref: PointRef; d: number } | null {
  let best: { ref: PointRef; d: number } | null = null
  let bestD = r * r
  // Walk from the last path down so the topmost/most recent one wins.
  for (let pi = state.paths.length - 1; pi >= 0; pi--) {
    const anchors = state.paths[pi].anchors
    for (let ai = 0; ai < anchors.length; ai++) {
      const d = dist2(anchors[ai], pt)
      if (d <= bestD) {
        bestD = d
        best = { ref: { path: pi, anchor: ai, part: 'anchor' }, d }
      }
    }
  }
  return best
}

/**
 * Closest control handle within `r`. Handles that rest on their anchor carry no
 * tangent and are not drawn, so they are not grabbable either; with
 * `requireVisible` only the paths whose handles the overlay shows are probed.
 */
function findHandleAt(pt: Vec, r: number, requireVisible: boolean): { ref: PointRef; d: number } | null {
  let best: { ref: PointRef; d: number } | null = null
  let bestD = r * r
  for (let pi = state.paths.length - 1; pi >= 0; pi--) {
    if (requireVisible && !pathHasSelection(pi) && pi !== state.active) continue
    const anchors = state.paths[pi].anchors
    for (let ai = 0; ai < anchors.length; ai++) {
      const a = anchors[ai]
      for (const part of ['in', 'out'] as const) {
        const h = part === 'in' ? { x: a.ix, y: a.iy } : { x: a.ox, y: a.oy }
        if (dist2(h, a) < 1e-12) continue // collapsed onto the anchor
        const d = dist2(h, pt)
        if (d <= bestD) {
          bestD = d
          best = { ref: { path: pi, anchor: ai, part }, d }
        }
      }
    }
  }
  return best
}

/**
 * Anchor-or-handle pick for the editing tools. Anchors win ties, the way GIMP
 * hit-tests with `preferred = GIMP_ANCHOR_ANCHOR`, so a handle parked next to
 * its anchor never steals the click.
 */
function pickPoint(pt: Vec, r: number, requireVisible: boolean): PointRef | null {
  const anchor = findAnchorAt(pt, r)
  const handle = findHandleAt(pt, r, requireVisible)
  if (anchor && handle) return handle.d < anchor.d ? handle.ref : anchor.ref
  return anchor?.ref ?? handle?.ref ?? null
}

function findSegmentAt(pt: Vec, r: number): { path: number; seg: number; t: number; d: number } | null {
  let best: { path: number; seg: number; t: number; d: number } | null = null
  for (let pi = state.paths.length - 1; pi >= 0; pi--) {
    const hit = nearestOnPath(state.paths[pi], pt)
    if (!hit || hit.d > r) continue
    if (!best || hit.d < best.d) best = { path: pi, seg: hit.seg, t: hit.t, d: hit.d }
  }
  return best
}

const ptOf = (p: ToolPointer): Vec => ({ x: p.x, y: p.y })

// ═══════════════════════════════════════════════════════════════════════════
//  Overlay
// ═══════════════════════════════════════════════════════════════════════════

/** Latest context, captured so the preview callback can map to screen space. */
let view: ToolContext | null = null

const COL_HALO = 'rgba(0, 0, 0, 0.72)'
const COL_LINE = 'rgba(255, 255, 255, 0.95)'
const COL_SEL = '#3b82f6'

function screenOf(x: number, y: number): [number, number] {
  if (!view) return [x, y]
  return view.docToScreen(x, y)
}

/** Trace the whole path onto the 2D context, in screen space. */
function traceSegments(c: CanvasRenderingContext2D, p: Path): void {
  if (p.anchors.length < 2) return
  const first = screenOf(p.anchors[0].x, p.anchors[0].y)
  c.moveTo(first[0], first[1])
  const segs = segmentCount(p)
  for (let i = 0; i < segs; i++) {
    const cu = segmentCubic(p, i)
    if (!cu) continue
    const c1 = screenOf(cu[1].x, cu[1].y)
    const c2 = screenOf(cu[2].x, cu[2].y)
    const p3 = screenOf(cu[3].x, cu[3].y)
    c.bezierCurveTo(c1[0], c1[1], c2[0], c2[1], p3[0], p3[1])
  }
  if (p.closed) c.closePath()
}

/** Two-pass stroke: a dark halo first, then the light core over it. */
function strokeTwice(c: CanvasRenderingContext2D, build: () => void): void {
  c.lineJoin = 'round'
  c.lineCap = 'round'
  c.strokeStyle = COL_HALO
  c.lineWidth = 3
  c.beginPath()
  build()
  c.stroke()
  c.strokeStyle = COL_LINE
  c.lineWidth = 1
  c.beginPath()
  build()
  c.stroke()
}

function drawAnchorMark(c: CanvasRenderingContext2D, x: number, y: number, selected: boolean): void {
  const half = selected ? 3.5 : 3
  c.beginPath()
  c.rect(x - half, y - half, half * 2, half * 2)
  c.fillStyle = selected ? COL_SEL : '#ffffff'
  c.fill()
  c.lineWidth = 1
  c.strokeStyle = COL_HALO
  c.stroke()
}

function drawHandleMark(c: CanvasRenderingContext2D, x: number, y: number, selected: boolean): void {
  c.beginPath()
  c.arc(x, y, selected ? 3.2 : 2.6, 0, Math.PI * 2)
  c.fillStyle = selected ? COL_SEL : '#ffffff'
  c.fill()
  c.lineWidth = 1
  c.strokeStyle = COL_HALO
  c.stroke()
}

/** Handles show on selected anchors, and on everything of the path being drawn. */
function handlesVisibleFor(pathIndex: number, anchorIndex: number): boolean {
  if (state.drawing && pathIndex === state.active) return true
  if (!options.showHandles) return false
  if (isSelected({ path: pathIndex, anchor: anchorIndex, part: 'anchor' })) return true
  return state.sel.some(r => r.path === pathIndex && r.anchor === anchorIndex)
}

function drawOverlay(c: CanvasRenderingContext2D): void {
  if (!view) return
  c.save()

  for (let pi = 0; pi < state.paths.length; pi++) {
    const p = state.paths[pi]
    if (p.anchors.length >= 2) strokeTwice(c, () => traceSegments(c, p))
  }

  // Rubber band from the last anchor of the path being drawn to the cursor.
  const cur = activePath()
  if (options.rubberBand && state.drawing && cur && cur.anchors.length > 0 && state.hover && !state.drag) {
    const a = cur.anchors[cur.anchors.length - 1]
    const from = screenOf(a.x, a.y)
    const ctrl = screenOf(a.ox, a.oy)
    const to = screenOf(state.hover.x, state.hover.y)
    c.save()
    c.globalAlpha = 0.7
    strokeTwice(c, () => {
      c.moveTo(from[0], from[1])
      c.bezierCurveTo(ctrl[0], ctrl[1], to[0], to[1], to[0], to[1])
    })
    c.restore()
  }

  // Free-hand capture, drawn raw while the gesture is running.
  if (state.raw.length > 1) {
    strokeTwice(c, () => {
      const p0 = screenOf(state.raw[0].x, state.raw[0].y)
      c.moveTo(p0[0], p0[1])
      for (let i = 1; i < state.raw.length; i++) {
        const s = screenOf(state.raw[i].x, state.raw[i].y)
        c.lineTo(s[0], s[1])
      }
    })
  }

  // Handles, then anchors on top of them.
  for (let pi = 0; pi < state.paths.length; pi++) {
    const p = state.paths[pi]
    for (let ai = 0; ai < p.anchors.length; ai++) {
      const a = p.anchors[ai]
      if (isEdgeAnchor(a) || !handlesVisibleFor(pi, ai)) continue
      const at = screenOf(a.x, a.y)
      for (const part of ['in', 'out'] as const) {
        const h = part === 'in' ? screenOf(a.ix, a.iy) : screenOf(a.ox, a.oy)
        strokeTwice(c, () => {
          c.moveTo(at[0], at[1])
          c.lineTo(h[0], h[1])
        })
        drawHandleMark(c, h[0], h[1], isSelected({ path: pi, anchor: ai, part }))
      }
    }
  }
  for (let pi = 0; pi < state.paths.length; pi++) {
    const p = state.paths[pi]
    for (let ai = 0; ai < p.anchors.length; ai++) {
      const a = p.anchors[ai]
      const s = screenOf(a.x, a.y)
      drawAnchorMark(c, s[0], s[1], isSelected({ path: pi, anchor: ai, part: 'anchor' }))
    }
  }

  c.restore()
}

/** Point count status - kept numeric so it needs no translation. */
function statusText(): string | null {
  const p = activePath()
  if (!p) return null
  if (state.drawing) return `${p.anchors.length} pts`
  const sel = state.sel.filter(r => r.part === 'anchor').length
  return sel > 0 ? `${sel}/${p.anchors.length} pts` : null
}

/** Re-arm the preview and repaint. Every mutating entry point ends with this. */
function sync(ctx: ToolContext): void {
  view = ctx
  ctx.setPreview(drawOverlay)
  ctx.setStatus(statusText())
  ctx.repaintOverlay()
}

/** Stop extending the active path, keeping it around for the anchor tools. */
function finishDrawing(ctx: ToolContext): void {
  const p = activePath()
  if (p && p.anchors.length < 2) {
    // A single click that never became a path is not worth keeping.
    state.paths.splice(state.active, 1)
    state.active = state.paths.length - 1
  }
  state.drawing = false
  state.drag = null
  state.raw = []
  pruneEmptyPaths()
  sync(ctx)
}

/** Escape: throw away whatever the gesture was building. */
function cancelGesture(ctx: ToolContext): void {
  if (state.drawing && state.active >= 0) {
    state.paths.splice(state.active, 1)
    state.active = state.paths.length - 1
  }
  state.drawing = false
  state.drag = null
  state.raw = []
  state.hover = null
  state.sel = []
  pruneEmptyPaths()
  sync(ctx)
}

/** Slop under which a press/release counts as a click rather than a drag. */
const clickSlop = (ctx: ToolContext): number => 3 / Math.max(0.05, ctx.zoom)

// ═══════════════════════════════════════════════════════════════════════════
//  1. `pen` - Bézier pen
// ═══════════════════════════════════════════════════════════════════════════

const penTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const r = hitRadius(ctx)
    const cur = activePath()

    // Clicking the first anchor of the path in progress closes it.
    if (state.drawing && cur && cur.anchors.length >= 2 && !cur.closed) {
      if (dist(cur.anchors[0], pt) <= r) {
        cur.closed = true
        state.drawing = false
        state.drag = null
        selectOnly(anchorRefsOf(state.active))
        sync(ctx)
        return
      }
    }

    // Clicking the free end of an existing open path resumes it.
    if (!state.drawing) {
      const hit = findAnchorAt(pt, r)?.ref ?? null
      const hitPath = hit ? state.paths[hit.path] : null
      if (hit && hitPath && !hitPath.closed && hit.anchor === hitPath.anchors.length - 1 && hitPath.anchors.length >= 1) {
        state.active = hit.path
        state.drawing = true
        state.drag = { kind: 'pen-handle', origin: pt, last: pt, ref: hit, moved: false }
        sync(ctx)
        return
      }
    }

    const path = state.drawing && cur ? cur : startPath()
    path.anchors.push(makeAnchor(pt.x, pt.y, 'corner'))
    const ref: PointRef = { path: state.active, anchor: path.anchors.length - 1, part: 'anchor' }
    selectOnly([ref])
    state.drag = { kind: 'pen-handle', origin: pt, last: pt, ref, moved: false }
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    state.hover = ptOf(p)
    const drag = state.drag
    if (drag && drag.kind === 'pen-handle' && drag.ref) {
      const path = state.paths[drag.ref.path]
      const a = path?.anchors[drag.ref.anchor]
      if (a) {
        if (dist(state.hover, drag.origin) > clickSlop(ctx)) drag.moved = true
        if (drag.moved) {
          // Drag pulls the outgoing handle; the incoming one mirrors it unless
          // Alt asks for a broken tangent (GIMP's non-SYMMETRIC move).
          a.ox = state.hover.x
          a.oy = state.hover.y
          if (p.altKey) {
            a.kind = 'corner'
          } else {
            a.kind = 'smooth'
            a.ix = 2 * a.x - a.ox
            a.iy = 2 * a.y - a.oy
          }
        }
      }
    }
    sync(ctx)
  },

  onUp(ctx) {
    state.drag = null
    sync(ctx)
  },

  onDoubleClick(ctx) {
    finishDrawing(ctx)
  },

  onCommit(ctx) {
    finishDrawing(ctx)
  },

  onCancel(ctx) {
    cancelGesture(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  2. `pen-free` - free-hand pen, fitted with Schneider's algorithm
// ═══════════════════════════════════════════════════════════════════════════

const penFreeTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.raw = [pt]
    state.drag = { kind: 'free', origin: pt, last: pt, moved: false }
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    if (state.drag?.kind === 'free') {
      const prev = state.raw[state.raw.length - 1]
      // One sample per document pixel is plenty: the fit smooths the rest.
      if (!prev || dist2(prev, pt) >= 1) {
        state.raw.push(pt)
        state.drag.moved = true
      }
    }
    sync(ctx)
  },

  onUp(ctx, p) {
    view = ctx
    if (state.drag?.kind !== 'free') {
      state.drag = null
      sync(ctx)
      return
    }
    const pt = ptOf(p)
    const prev = state.raw[state.raw.length - 1]
    if (!prev || dist2(prev, pt) > 1e-9) state.raw.push(pt)

    const raw = state.raw
    state.raw = []
    state.drag = null

    if (raw.length < 2) {
      sync(ctx)
      return
    }
    // A gesture that ends where it started is meant to be a closed path.
    const closeIt = raw.length > 8 && dist(raw[0], raw[raw.length - 1]) <= hitRadius(ctx) * 1.5
    const pts = closeIt ? [...raw, raw[0]] : raw
    const cubics = fitCurve(pts, options.fitTolerance)
    if (cubics.length === 0) {
      sync(ctx)
      return
    }
    const path = pathFromCubics(cubics, closeIt)
    state.paths.push(path)
    state.active = state.paths.length - 1
    state.drawing = false
    selectOnly(anchorRefsOf(state.active))
    sync(ctx)
  },

  onCancel(ctx) {
    state.raw = []
    state.drag = null
    sync(ctx)
  },

  onCommit(ctx) {
    finishDrawing(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  3. `pen-curvature` - clicks only, tangents derived from the neighbours
// ═══════════════════════════════════════════════════════════════════════════

const penCurvatureTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const r = hitRadius(ctx)
    const cur = activePath()

    if (state.drawing && cur && cur.anchors.length >= 2 && !cur.closed && dist(cur.anchors[0], pt) <= r) {
      cur.closed = true
      smoothTangents(cur)
      state.drawing = false
      state.drag = null
      selectOnly(anchorRefsOf(state.active))
      sync(ctx)
      return
    }

    // Grabbing an existing anchor moves it and re-derives the tangents live.
    const hit = findAnchorAt(pt, r)?.ref ?? null
    if (hit) {
      state.active = hit.path
      selectOnly([hit])
      state.drag = { kind: 'anchor', origin: pt, last: pt, ref: hit, moved: false }
      sync(ctx)
      return
    }

    const path = state.drawing && cur ? cur : startPath()
    path.anchors.push(makeAnchor(pt.x, pt.y, 'smooth'))
    smoothTangents(path)
    selectOnly([{ path: state.active, anchor: path.anchors.length - 1, part: 'anchor' }])
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    const drag = state.drag
    if (drag?.kind === 'anchor' && drag.ref) {
      const path = state.paths[drag.ref.path]
      const a = path?.anchors[drag.ref.anchor]
      if (a) {
        moveAnchor(a, pt)
        smoothTangents(path)
        drag.moved = true
      }
    }
    sync(ctx)
  },

  onUp(ctx) {
    state.drag = null
    sync(ctx)
  },

  onDoubleClick(ctx) {
    finishDrawing(ctx)
  },

  onCommit(ctx) {
    finishDrawing(ctx)
  },

  onCancel(ctx) {
    cancelGesture(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  4. `anchor-add` - De Casteljau insertion, shape preserved
// ═══════════════════════════════════════════════════════════════════════════

const anchorAddTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const r = hitRadius(ctx)
    // Never add a second anchor on top of an existing one.
    if (findAnchorAt(pt, r)) {
      sync(ctx)
      return
    }
    const hit = findSegmentAt(pt, r * 1.5)
    if (!hit) {
      sync(ctx)
      return
    }
    const path = state.paths[hit.path]
    const at = insertAnchor(path, hit.seg, hit.t)
    if (at >= 0) {
      state.active = hit.path
      selectOnly([{ path: hit.path, anchor: at, part: 'anchor' }])
      state.drag = { kind: 'anchor', origin: pt, last: pt, ref: state.sel[0], moved: false }
    }
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    const drag = state.drag
    if (drag?.kind === 'anchor' && drag.ref) {
      const a = state.paths[drag.ref.path]?.anchors[drag.ref.anchor]
      if (a && dist(pt, drag.origin) > clickSlop(ctx)) {
        moveAnchor(a, pt)
        drag.moved = true
      }
    }
    sync(ctx)
  },

  onUp(ctx) {
    state.drag = null
    sync(ctx)
  },

  onCancel(ctx) {
    state.drag = null
    sync(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  5. `anchor-remove`
// ═══════════════════════════════════════════════════════════════════════════

const anchorRemoveTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const hit = findAnchorAt(pt, hitRadius(ctx))?.ref ?? null
    if (!hit) {
      sync(ctx)
      return
    }
    const path = state.paths[hit.path]
    removeAnchor(path, hit.anchor)
    state.sel = []
    state.active = hit.path
    pruneEmptyPaths()
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    state.hover = ptOf(p)
    sync(ctx)
  },

  onCancel(ctx) {
    state.drag = null
    sync(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  6. `anchor-convert` - corner ⇄ smooth, and handle editing
// ═══════════════════════════════════════════════════════════════════════════

const anchorConvertTool: ToolHandler = {
  cursor: 'crosshair',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const r = hitRadius(ctx)

    const hit = pickPoint(pt, r, false)
    if (hit && hit.part !== 'anchor') {
      state.active = hit.path
      selectOnly([hit])
      state.drag = { kind: 'handle', origin: pt, last: pt, ref: hit, moved: false }
      sync(ctx)
      return
    }
    if (hit) {
      state.active = hit.path
      selectOnly([hit])
      // The toggle happens on release; a drag pulls handles out instead.
      state.drag = { kind: 'pull', origin: pt, last: pt, ref: hit, moved: false }
    } else {
      state.sel = []
    }
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    const drag = state.drag
    if (!drag?.ref) {
      sync(ctx)
      return
    }
    const a = state.paths[drag.ref.path]?.anchors[drag.ref.anchor]
    if (!a) {
      sync(ctx)
      return
    }
    if (dist(pt, drag.origin) > clickSlop(ctx)) drag.moved = true
    if (!drag.moved) {
      sync(ctx)
      return
    }
    if (drag.kind === 'handle' && (drag.ref.part === 'in' || drag.ref.part === 'out')) {
      moveHandle(a, drag.ref.part, pt, a.kind === 'smooth' && !p.altKey)
      if (p.altKey) a.kind = 'corner'
    } else if (drag.kind === 'pull') {
      a.ox = pt.x
      a.oy = pt.y
      if (p.altKey) {
        a.kind = 'corner'
      } else {
        a.kind = 'smooth'
        a.ix = 2 * a.x - a.ox
        a.iy = 2 * a.y - a.oy
      }
    }
    sync(ctx)
  },

  onUp(ctx) {
    const drag = state.drag
    if (drag && !drag.moved && drag.kind === 'pull' && drag.ref) {
      const path = state.paths[drag.ref.path]
      if (path) toggleAnchorKind(path, drag.ref.anchor)
    }
    state.drag = null
    sync(ctx)
  },

  onCancel(ctx) {
    state.drag = null
    sync(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  7. `path-select` - pick and move whole paths
// ═══════════════════════════════════════════════════════════════════════════

/** Move every point of `refs` by a delta, without moving a handle twice. */
function moveSelection(refs: readonly PointRef[], dx: number, dy: number): void {
  const movedAnchors = new Set<string>()
  for (const ref of refs) {
    const a = state.paths[ref.path]?.anchors[ref.anchor]
    if (!a) continue
    if (ref.part === 'anchor') {
      moveAnchor(a, { x: a.x + dx, y: a.y + dy })
      movedAnchors.add(`${ref.path}:${ref.anchor}`)
    }
  }
  for (const ref of refs) {
    if (ref.part === 'anchor') continue
    if (movedAnchors.has(`${ref.path}:${ref.anchor}`)) continue
    const a = state.paths[ref.path]?.anchors[ref.anchor]
    if (!a) continue
    if (ref.part === 'in') {
      a.ix += dx
      a.iy += dy
    } else {
      a.ox += dx
      a.oy += dy
    }
  }
}

function hitWholePath(pt: Vec, r: number): number {
  const seg = findSegmentAt(pt, r * 1.5)
  if (seg) return seg.path
  for (let pi = state.paths.length - 1; pi >= 0; pi--) {
    const p = state.paths[pi]
    if (p.closed && pathContains(p, pt)) return pi
  }
  return -1
}

const pathSelectTool: ToolHandler = {
  cursor: 'default',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const pi = hitWholePath(pt, hitRadius(ctx))
    if (pi < 0) {
      if (!p.shiftKey) state.sel = []
      state.drag = null
      sync(ctx)
      return
    }
    state.active = pi
    state.drawing = false
    const refs = anchorRefsOf(pi)
    if (p.shiftKey) {
      const known = new Set(state.sel.map(r => `${r.path}:${r.anchor}:${r.part}`))
      selectOnly([...state.sel, ...refs.filter(r => !known.has(`${r.path}:${r.anchor}:${r.part}`))])
    } else if (!pathHasSelection(pi)) {
      selectOnly(refs)
    }
    state.drag = { kind: 'path', origin: pt, last: pt, moved: false }
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    const drag = state.drag
    if (drag?.kind === 'path') {
      const dx = pt.x - drag.last.x
      const dy = pt.y - drag.last.y
      if (dx !== 0 || dy !== 0) {
        // Whole paths move as a block: every anchor of every touched path.
        const paths = new Set(state.sel.map(r => r.path))
        for (const pi of paths) moveSelection(anchorRefsOf(pi), dx, dy)
        drag.last = pt
        drag.moved = true
      }
    }
    sync(ctx)
  },

  onUp(ctx) {
    state.drag = null
    sync(ctx)
  },

  onCancel(ctx) {
    state.drag = null
    state.sel = []
    sync(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  8. `direct-select` - pick and move a single anchor or handle
// ═══════════════════════════════════════════════════════════════════════════

const directSelectTool: ToolHandler = {
  cursor: 'default',

  onDown(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    const r = hitRadius(ctx)

    const hit = pickPoint(pt, r, true)
    if (hit && hit.part !== 'anchor') {
      state.active = hit.path
      selectOnly([hit])
      state.drag = { kind: 'handle', origin: pt, last: pt, ref: hit, moved: false }
      sync(ctx)
      return
    }

    if (hit) {
      state.active = hit.path
      state.drawing = false
      if (p.shiftKey) toggleSelected(hit)
      else if (!isSelected(hit)) selectOnly([hit])
      state.drag = { kind: 'anchor', origin: pt, last: pt, ref: hit, moved: false }
      sync(ctx)
      return
    }

    // On a segment: grab its two ends, which drags the segment as a whole.
    const seg = findSegmentAt(pt, r * 1.5)
    if (seg) {
      const path = state.paths[seg.path]
      const ends = segmentEnds(path, seg.seg)
      if (ends) {
        state.active = seg.path
        selectOnly(ends.map(i => ({ path: seg.path, anchor: i, part: 'anchor' as const })))
        state.drag = { kind: 'anchor', origin: pt, last: pt, moved: false }
        sync(ctx)
        return
      }
    }

    if (!p.shiftKey) state.sel = []
    state.drag = null
    sync(ctx)
  },

  onMove(ctx, p) {
    view = ctx
    const pt = ptOf(p)
    state.hover = pt
    const drag = state.drag
    if (!drag) {
      sync(ctx)
      return
    }
    if (dist(pt, drag.origin) > clickSlop(ctx)) drag.moved = true
    if (!drag.moved) {
      sync(ctx)
      return
    }
    if (drag.kind === 'handle' && drag.ref && (drag.ref.part === 'in' || drag.ref.part === 'out')) {
      const a = state.paths[drag.ref.path]?.anchors[drag.ref.anchor]
      if (a) {
        moveHandle(a, drag.ref.part, pt, a.kind === 'smooth' && !p.altKey)
        if (p.altKey) a.kind = 'corner'
      }
    } else if (drag.kind === 'anchor') {
      const dx = pt.x - drag.last.x
      const dy = pt.y - drag.last.y
      if (dx !== 0 || dy !== 0) moveSelection(state.sel, dx, dy)
    }
    drag.last = pt
    sync(ctx)
  },

  onUp(ctx) {
    state.drag = null
    sync(ctx)
  },

  onCancel(ctx) {
    state.drag = null
    state.sel = []
    sync(ctx)
  },
}

// ═══════════════════════════════════════════════════════════════════════════
//  Registration
// ═══════════════════════════════════════════════════════════════════════════

registerTool('pen', penTool)
registerTool('pen-free', penFreeTool)
registerTool('pen-curvature', penCurvatureTool)
registerTool('anchor-add', anchorAddTool)
registerTool('anchor-remove', anchorRemoveTool)
registerTool('anchor-convert', anchorConvertTool)
registerTool('path-select', pathSelectTool)
registerTool('direct-select', directSelectTool)

export {
  penTool,
  penFreeTool,
  penCurvatureTool,
  anchorAddTool,
  anchorRemoveTool,
  anchorConvertTool,
  pathSelectTool,
  directSelectTool,
}
