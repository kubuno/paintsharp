import { useCallback, useRef, useEffect, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type PathPoint, type PathElement, type VectorElement, type SymmetryElement, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { type RawSample, StrokeStabilizer } from '../../apexFreehand'
import { pathBounds } from '../geometry'
import { CanvasState, PenProgress, Tool, newId } from '../common'
import { drawFreehandOverlay, drawGradientOverlay, drawPenOverlay, renderCanvas, setOnImageDecoded, renderNodeOverlay } from '../render'
import { SnapGuide } from '../snap'
import { FreehandOpts } from '../embed'

export interface UseCanvasRenderParams {
  canvasRef: RefObject<HTMLCanvasElement | null>
  cs: CanvasState
  curFillRef: RefObject<string>
  curStrokeRef: RefObject<string>
  fhOpts: FreehandOpts
  freehandRef: RefObject<{ samples: RawSample[]; stab: StrokeStabilizer; pen: boolean; } | null>
  freehandTick: number
  gridOn: boolean
  gridSize: 20
  guides: { vx: SnapGuide[]; hy: SnapGuide[]; }
  guidesOn: boolean
  hoverAngle: { x: number; y: number; deg: number; a1: number; a2: number; } | null
  marquee: { x: number; y: number; w: number; h: number; } | null
  nodeSel: number[]
  outlineMode: boolean
  pageData: VectorPageData
  penProgress: PenProgress | null
  penRef: RefObject<PenProgress | null>
  placeInDrawSym: (prev: VectorPageData, elId: string) => VectorPageData
  pushHistory: () => void
  rulersOn: boolean
  selectedIds: string[]
  setCs: Dispatch<SetStateAction<CanvasState>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setPenProgress: (p: PenProgress | null) => void
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  setTool: Dispatch<SetStateAction<Tool>>
  snapTouch: { x: number; y: number; } | null
  symBoxClone: string | null
  symCenter: { x: number; y: number; } | null
  symCount: number
  symLive: "radial" | "h" | "v" | "vh" | "off"
  t: TFunction<"paintsharp", undefined>
  tempGuide: { type: "h" | "v"; position: number; } | null
  tool: Tool
}

export function useCanvasRender(p: UseCanvasRenderParams) {
  const {
    canvasRef, cs, curFillRef, curStrokeRef, fhOpts, freehandRef, freehandTick, gridOn, gridSize, guides,
    guidesOn, hoverAngle, marquee, nodeSel, outlineMode, pageData, penProgress, penRef, placeInDrawSym,
    pushHistory, rulersOn, selectedIds, setCs, setPageData, setPenProgress, setSelectedIds, setTool,
    snapTouch, symBoxClone, symCenter, symCount, symLive, t, tempGuide, tool,
  } = p


  // ── Commit pen path ──────────────────────────────────────────────────────────
  const commitPenPath = useCallback((points: PathPoint[], closed: boolean) => {
    if (points.length < 2) { setPenProgress(null); return }
    pushHistory()
    const { x, y, w, h } = pathBounds(points, closed)
    const newEl: PathElement = {
      id: newId(), type: 'path', name: t('apex_path_name'),
      x, y, w: w || 1, h: h || 1,
      rotation: 0, visible: true, locked: false, opacity: 100,
      zIndex: 0, // set below
      // Inherit the active paint (same defaults as the predefined shapes).
      fill: closed ? { type: 'solid', color: curFillRef.current, opacity: 100 } : { type: 'none' },
      stroke: { color: curStrokeRef.current, opacity: 100, width: 2, dashArray: [] },
      points,
      closed,
    }
    setPageData(prev => {
      const el = { ...newEl, zIndex: prev.elements.length }
      // Live symmetry: drop the new path into the drawing container.
      return placeInDrawSym({ ...prev, elements: [...prev.elements, el] }, el.id)
    })
    setSelectedIds([newEl.id])
    setPenProgress(null)
    // Switch to node editing: the freshly created path is immediately
    // editable (anchors + handles) instead of falling back to the selection.
    setTool('node')
  }, [t, pushHistory, placeInDrawSym])

  // ── Render ─────────────────────────────────────────────────────────────────
  // The backing store is only re-allocated when the canvas size / DPR actually
  // changes (setting canvas.width forces a full GPU surface realloc per frame).
  const canvasSizeRef = useRef({ w: 0, h: 0, dpr: 0 })
  const sceneCacheRef = useRef<{ canvas: HTMLCanvasElement; key: unknown[] } | null>(null)
  const doRender = useCallback(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const dpr = window.devicePixelRatio || 1
    const { width: w, height: h } = canvas.getBoundingClientRect()
    const sz = canvasSizeRef.current
    if (sz.w !== w || sz.h !== h || sz.dpr !== dpr) {
      canvas.width  = Math.round(w * dpr)
      canvas.height = Math.round(h * dpr)
      canvasSizeRef.current = { w, h, dpr }
    }
    const grid = { size: gridSize, on: gridOn }
    const view = { rulers: rulersOn, guidesOn, outline: outlineMode, tempGuide,
      symmetry: (() => {
        // A selected symmetry container (or a container of a selected child)
        // shows its own movable axes; else the drawing-mode centre.
        for (const id of selectedIds) {
          const el = pageData.elements.find(e => e.id === id); if (!el) continue
          let cur: VectorElement | undefined = el
          const seen = new Set<string>()
          while (cur) {
            if (cur.type === 'symmetry') { const s = cur as SymmetryElement; return { mode: s.symMode, count: s.symCount, cx: s.cx, cy: s.cy, rot: s.rotation || 0 } }
            if (!cur.parentId || seen.has(cur.parentId)) break
            seen.add(cur.parentId); cur = pageData.elements.find(e => e.id === cur!.parentId)
          }
        }
        if (symLive === 'off') return null
        const ab = pageData.artboards[0]
        const c = symCenter ?? (ab ? { x: ab.x + ab.width / 2, y: ab.y + ab.height / 2 } : null)
        return c ? { mode: symLive, count: symCount, cx: c.x, cy: c.y, rot: 0 } : null
      })(), snapTouch }
    // Cached scene layer: the artwork (bg + artboards + grid + elements) is rasterised
    // to an offscreen bitmap and rebuilt ONLY when a scene input changes (pageData, cs,
    // size, grid, outline). Overlay-only frames - hover, marquee, selection, guides,
    // snap - just blit the bitmap and repaint overlays, skipping vector rasterisation.
    const dw = Math.round(w * dpr), dh = Math.round(h * dpr)
    const key: unknown[] = [pageData, cs, dw, dh, gridOn, gridSize, outlineMode]
    let cache = sceneCacheRef.current
    if (!cache || key.some((v, i) => v !== cache!.key[i])) {
      if (!cache) { cache = { canvas: document.createElement('canvas'), key }; sceneCacheRef.current = cache }
      const oc = cache.canvas
      if (oc.width !== dw || oc.height !== dh) { oc.width = dw; oc.height = dh }
      const octx = oc.getContext('2d')
      if (octx) {
        octx.setTransform(1, 0, 0, 1, 0, 0); octx.clearRect(0, 0, dw, dh)
        renderCanvas(octx, w, h, pageData, cs, [], dpr, null, undefined, grid, { rulers: false, guidesOn: false, outline: outlineMode }, null, null, 'scene')
      }
      cache.key = key
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.drawImage(cache.canvas, 0, 0)
    renderCanvas(ctx, w, h, pageData, cs, tool === 'node' ? [] : selectedIds, dpr, marquee, guides, grid, view, symBoxClone, hoverAngle, 'overlays')
    const pen = penRef.current
    if (pen && pen.points.length > 0) drawPenOverlay(ctx, pen, cs, dpr)
    const fh = freehandRef.current
    if (fh) drawFreehandOverlay(ctx, fh.samples, cs, dpr,
      tool === 'brush' ? fhOpts.brushSize : fhOpts.pencilWidth, fhOpts.color)
    if (tool === 'node' && selectedIds.length === 1) {
      const pe = pageData.elements.find(el => el.id === selectedIds[0])
      if (pe && pe.type === 'path') {
        renderNodeOverlay(ctx, pe as PathElement, cs, dpr, nodeSel)
        // Symmetry: expose each clone's mesh too, so its nodes/handles can be edited
        // (the edit maps back onto the source through the clone's inverse isometry).
        for (const c of pageData.elements)
          if (c.symOf === pe.id && c.type === 'path' && c.visible) renderNodeOverlay(ctx, c as PathElement, cs, dpr, nodeSel, true)
      }
    }
    if (tool === 'select' && selectedIds.length === 1) {
      const ge = pageData.elements.find(el => el.id === selectedIds[0])
      if (ge && (ge.fill.type === 'linear-gradient' || ge.fill.type === 'radial-gradient')) drawGradientOverlay(ctx, ge, cs, dpr)
    }
  }, [pageData, cs, selectedIds, marquee, tool, nodeSel, guides, snapTouch, gridOn, rulersOn, guidesOn, outlineMode, tempGuide, fhOpts, symLive, symCount, symCenter, symBoxClone, hoverAngle])

  // Always-latest doRender for imperative repaint triggers (image decode, resize).
  const doRenderRef = useRef(doRender)
  useEffect(() => { doRenderRef.current = doRender }, [doRender])
  // Coalesce repaints to one per animation frame: several state changes or imperative
  // triggers in the same frame schedule a SINGLE doRender via requestAnimationFrame
  // (high-frequency pointer moves no longer paint more than once per displayed frame).
  // scheduleRender is stable ([] deps) and reads the latest doRender through the ref, so
  // image-decode / resize subscriptions never need to re-subscribe (no stale closures).
  const rafRef = useRef<number | null>(null)
  const scheduleRender = useCallback(() => {
    if (rafRef.current != null) return
    rafRef.current = requestAnimationFrame(() => { rafRef.current = null; doRenderRef.current() })
  }, [])
  useEffect(() => () => { if (rafRef.current != null) cancelAnimationFrame(rafRef.current) }, [])
  useEffect(() => { scheduleRender() }, [doRender, penProgress, freehandTick, scheduleRender])
  // Repaint when an image bitmap finishes decoding (imports, project reload).
  useEffect(() => { setOnImageDecoded(() => scheduleRender()); return () => { setOnImageDecoded(null) } }, [scheduleRender])

  // Resize observer
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const obs = new ResizeObserver(() => scheduleRender())
    obs.observe(canvas)
    return () => obs.disconnect()
  }, [scheduleRender])

  // Wheel: Ctrl/Cmd+scroll (and trackpad pinch, which reports ctrlKey) zooms at
  // the cursor; plain scroll pans; Shift+scroll pans horizontally.
  // Attached as a NATIVE non-passive listener: React registers `onWheel` as
  // passive, so preventDefault() was silently ignored and Ctrl+wheel triggered
  // the BROWSER page zoom instead of the canvas zoom.
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const handler = (e: WheelEvent) => {
      e.preventDefault()
      // Normalize delta units (1 = lines, 2 = pages → pixels).
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 120 : 1
      const dx = e.deltaX * unit, dy = e.deltaY * unit
      if (e.ctrlKey || e.metaKey) {
        const rect = canvas.getBoundingClientRect()
        const mx = e.clientX - rect.left, my = e.clientY - rect.top
        // Exponential scaling: smooth for fractional trackpad-pinch deltas,
        // ≈ ×1.2 per mouse-wheel notch.
        const factor = Math.exp(-dy * 0.0015)
        setCs(prev => {
          const nz = Math.min(20, Math.max(0.02, prev.zoom * factor))
          const k = nz / prev.zoom
          return { ...prev, zoom: nz, panX: mx - (mx - prev.panX) * k, panY: my - (my - prev.panY) * k }
        })
      } else if (e.shiftKey) {
        setCs(prev => ({ ...prev, panX: prev.panX - (dx || dy) }))
      } else {
        setCs(prev => ({ ...prev, panX: prev.panX - dx, panY: prev.panY - dy }))
      }
    }
    canvas.addEventListener('wheel', handler, { passive: false })
    return () => canvas.removeEventListener('wheel', handler)
  }, [])
  return {
    commitPenPath,
  }
}
