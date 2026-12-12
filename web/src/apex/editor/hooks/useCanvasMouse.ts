import { useEffect, useRef, useCallback, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { StrokeStabilizer, sampleWidths, brushRibbon, ribbonToPathPoints, fitFreehandPath, type RawSample } from '../../apexFreehand'
import { type PathElement, type SymmetryElement, type VectorElement, type TextElement, type PathPoint, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { NodeHit, RULER_PX, hitHandle, hitNode, toCanvas } from '../render'
import { cloneEl, handlesColinear, insertAnchor, localToWorld, nearestOnPath, reflowAuto, rotateHandlePos, toggleAnchorSmooth, translateEl, worldToLocal } from '../pathEdit'
import { descendantIds, effHidden, effLocked, expandUnitForMove, orientedContainerBox, renderLeaves, symContainerOf } from '../tree'
import { elBBox, elCornerAngles, hitTest, isContainer, isRoundableShape, pathBounds, radiusHandleGeom, radiusHandleLocal, rotateContainerFrame, rotateElementAround, scaleElementInFrame, selBBox, symCloneInverse, toElementLocal } from '../geometry'
import { SNAP_PX, SnapBox, SnapCand, SnapGuide, bestSnap, gradientLine, snapGuideFor, snapTargets, tangentSnap } from '../snap'
import { CanvasState, PenProgress, ShapeEntry, Tool, measureText, newId } from '../common'
import { LibShape, SHAPE_DEFS, defaultShapeParams, regenShapePoints } from '../shapes'
import { FreehandOpts } from '../embed'

export interface UseCanvasMouseParams {
  activeSymContext: () => { cx: number; cy: number; targets: string[]; } | null
  canvasRef: RefObject<HTMLCanvasElement | null>
  commitPenPath: (points: PathPoint[], closed: boolean) => void
  cs: CanvasState
  csRef: RefObject<CanvasState>
  curFillRef: RefObject<string>
  curShapeRef: RefObject<ShapeEntry>
  curStrokeRef: RefObject<string>
  dragRef: RefObject<{ type: "pan" | "move" | "create" | "resize" | "rotate" | "radius" | "marquee" | "nodemarquee" | "node" | "viewrotate" | "gradient" | "freehand" | "newguide" | "guide" | "symcenter"; startX: number; startY: number; canvasX: number; canvasY: number; handleIdx?: number; snapshot?: VectorElement; newEl?: VectorElement; shape?: Tool; moves?: VectorElement[]; cx?: number; cy?: number; startRot?: number; startAng?: number; moved?: boolean; nodeHit?: NodeHit; nodeGroup?: number[]; breakSym?: boolean; w0x?: number; w0y?: number; gradHandle?: "start" | "end" | number; guideType?: "h" | "v"; guideId?: string; symTargets?: string[]; snapTg?: { xs: SnapCand[]; ys: SnapCand[]; }; dupIds?: string[]; origIds?: string[]; symPtInv?: (x: number, y: number) => { x: number; y: number; }; rotates?: VectorElement[]; scales?: VectorElement[]; resizeCtx?: { px: number; py: number; ang: number; lx: number; ly: number; lw: number; lh: number; handle: number; }; } | null>
  fhOptsRef: RefObject<FreehandOpts>
  freehandRef: RefObject<{ samples: RawSample[]; stab: StrokeStabilizer; pen: boolean; } | null>
  gridOnRef: RefObject<boolean>
  gridSize: 20
  guidesLockedRef: RefObject<boolean>
  guidesOnRef: RefObject<boolean>
  hoverAngleRef: RefObject<{ x: number; y: number; deg: number; a1: number; a2: number; } | null>
  marqueeRectRef: RefObject<{ x: number; y: number; w: number; h: number; } | null>
  marqueeRef: RefObject<{ x: number; y: number; } | null>
  nodeSelRef: RefObject<number[]>
  pageData: VectorPageData
  pageDataRef: RefObject<VectorPageData>
  past: RefObject<VectorPageData[]>
  penRef: RefObject<PenProgress | null>
  placeInDrawSym: (prev: VectorPageData, elId: string) => VectorPageData
  pushHistory: () => void
  rulersOnRef: RefObject<boolean>
  selectedIds: string[]
  selectedIdsRef: RefObject<string[]>
  setCs: Dispatch<SetStateAction<CanvasState>>
  setFreehandTick: Dispatch<SetStateAction<number>>
  setGuides: Dispatch<SetStateAction<{ vx: SnapGuide[]; hy: SnapGuide[]; }>>
  setHoverAngle: Dispatch<SetStateAction<{ x: number; y: number; deg: number; a1: number; a2: number; } | null>>
  setMarquee: Dispatch<SetStateAction<{ x: number; y: number; w: number; h: number; } | null>>
  setMidPan: Dispatch<SetStateAction<boolean>>
  setNodeSel: Dispatch<SetStateAction<number[]>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setPenProgress: (p: PenProgress | null) => void
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  setSnapTouch: Dispatch<SetStateAction<{ x: number; y: number; } | null>>
  setSymBoxClone: Dispatch<SetStateAction<string | null>>
  setSymCenter: Dispatch<SetStateAction<{ x: number; y: number; } | null>>
  setTempGuide: Dispatch<SetStateAction<{ type: "h" | "v"; position: number; } | null>>
  setTool: Dispatch<SetStateAction<Tool>>
  snapOnRef: RefObject<boolean>
  snapTouchRef: RefObject<{ x: number; y: number; } | null>
  symBoxClone: string | null
  symBoxCloneRef: RefObject<string | null>
  symRef: RefObject<{ mode: "radial" | "h" | "v" | "vh" | "off"; count: number; }>
  t: TFunction<"paintsharp", undefined>
  tool: Tool
  toolRef: RefObject<Tool>
}

export function useCanvasMouse(p: UseCanvasMouseParams) {
  const {
    activeSymContext, canvasRef, commitPenPath, cs, csRef, curFillRef, curShapeRef, curStrokeRef, dragRef,
    fhOptsRef, freehandRef, gridOnRef, gridSize, guidesLockedRef, guidesOnRef, hoverAngleRef, marqueeRectRef,
    marqueeRef, nodeSelRef, pageData, pageDataRef, past, penRef, placeInDrawSym, pushHistory, rulersOnRef,
    selectedIds, selectedIdsRef, setCs, setFreehandTick, setGuides, setHoverAngle, setMarquee, setMidPan,
    setNodeSel, setPageData, setPenProgress, setSelectedIds, setSnapTouch, setSymBoxClone, setSymCenter,
    setTempGuide, setTool, snapOnRef, snapTouchRef, symBoxClone, symBoxCloneRef, symRef, t, tool, toolRef,
  } = p

  useEffect(() => { csRef.current = cs }, [cs])
  useEffect(() => { pageDataRef.current = pageData }, [pageData])
  useEffect(() => { selectedIdsRef.current = selectedIds }, [selectedIds])
  // Drop the clone-box proxy whenever the selection is no longer exactly that clone's
  // source (panel pick, Escape, Ctrl+A, another object…) or the clone disappeared.
  useEffect(() => {
    if (!symBoxClone) return
    const clone = pageData.elements.find(e => e.id === symBoxClone)
    if (!clone?.symOf || selectedIds.length !== 1 || selectedIds[0] !== clone.symOf) setSymBoxClone(null)
  }, [selectedIds, symBoxClone, pageData.elements])
  useEffect(() => { toolRef.current = tool }, [tool])

  // Only one pointer drives the canvas at a time (palm rejection on tablets):
  // the pointer that started a drag owns it until release.
  const activePtrRef = useRef<number | null>(null)

  const onMouseDown = useCallback((e: React.MouseEvent) => {
    // A second pointer (palm, extra finger) must not hijack an active drag.
    if (dragRef.current) return
    if (hoverAngleRef.current) setHoverAngle(null)   // drop the corner readout once a gesture starts
    const canvas = canvasRef.current!
    const pev = e as React.PointerEvent
    // Middle-button drag pans the workspace like the hand tool, whatever the active tool.
    if (e.button === 1) {
      e.preventDefault()
      if (pev.pointerId !== undefined) {
        activePtrRef.current = pev.pointerId
        try { canvas.setPointerCapture(pev.pointerId) } catch { /* unsupported pointer */ }
      }
      const cs0 = csRef.current
      dragRef.current = { type: 'pan', startX: e.clientX, startY: e.clientY, canvasX: cs0.panX, canvasY: cs0.panY }
      setMidPan(true)
      return
    }
    if (e.button !== 0) return
    if (pev.pointerId !== undefined) {
      activePtrRef.current = pev.pointerId
      // Capture so strokes / drags keep tracking outside the canvas bounds.
      try { canvas.setPointerCapture(pev.pointerId) } catch { /* unsupported pointer */ }
    }
    const rect   = canvas.getBoundingClientRect()
    const cs_    = csRef.current
    const pt     = toCanvas(e, rect, cs_)
    const currentTool = toolRef.current

    // Drag a new guide out of a ruler (any tool).
    const sxp = e.clientX - rect.left, syp = e.clientY - rect.top
    if (rulersOnRef.current && !cs_.rot && (sxp <= RULER_PX || syp <= RULER_PX)) {
      const gtype: 'h' | 'v' = sxp <= RULER_PX && syp > RULER_PX ? 'v' : 'h'
      dragRef.current = { type: 'newguide', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, guideType: gtype }
      setTempGuide({ type: gtype, position: gtype === 'v' ? pt.x : pt.y })
      return
    }

    if (currentTool === 'hand') {
      dragRef.current = { type: 'pan', startX: e.clientX, startY: e.clientY, canvasX: cs_.panX, canvasY: cs_.panY }
      return
    }

    // Drag the LIVE-symmetry centre handle (movable axes/pivot).
    {
      const sc = activeSymContext()
      if (sc && Math.hypot(pt.x - sc.cx, pt.y - sc.cy) <= 10 / cs_.zoom) {
        if (sc.targets.length) pushHistory()   // moving attached centres edits the document
        dragRef.current = { type: 'symcenter', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, symTargets: sc.targets }
        return
      }
    }

    // Freehand capture (pencil / brush) with live stroke stabilization.
    // Stylus pointers record pressure per sample (drives the brush width).
    if (currentTool === 'pencil' || currentTool === 'brush') {
      const stab = new StrokeStabilizer(fhOptsRef.current.stabilizer / 100)
      const p0 = stab.feed(pt.x, pt.y, cs_.zoom)
      const isPen = pev.pointerType === 'pen'
      freehandRef.current = {
        samples: [{ x: p0.x, y: p0.y, t: performance.now(), p: isPen ? (pev.pressure || 0.5) : undefined }],
        stab, pen: isPen,
      }
      dragRef.current = { type: 'freehand', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y }
      setFreehandTick(tk => tk + 1)
      return
    }

    // Zoom tool: click = zoom in, Alt-click = zoom out, centred on the cursor.
    if (currentTool === 'zoom') {
      const mx = e.clientX - rect.left, my = e.clientY - rect.top
      const factor = e.altKey ? 1 / 1.4 : 1.4
      setCs(prev => {
        const nz = Math.min(20, Math.max(0.02, prev.zoom * factor))
        const k = nz / prev.zoom
        return { ...prev, zoom: nz, panX: mx - (mx - prev.panX) * k, panY: my - (my - prev.panY) * k }
      })
      return
    }

    // Rotate-view tool: drag around the viewport centre.
    if (currentTool === 'rotateview') {
      const ccx = rect.width / 2, ccy = rect.height / 2
      const w0 = toCanvas({ clientX: rect.left + ccx, clientY: rect.top + ccy }, rect, cs_)
      dragRef.current = {
        type: 'viewrotate', startX: e.clientX, startY: e.clientY, canvasX: ccx, canvasY: ccy,
        startAng: Math.atan2(e.clientY - rect.top - ccy, e.clientX - rect.left - ccx),
        startRot: cs_.rot ?? 0, w0x: w0.x, w0y: w0.y, cx: ccx, cy: ccy,
      }
      return
    }

    if (currentTool === 'pen') {
      const pen = penRef.current
      if (!pen) {
        setPenProgress({ points: [{ x: pt.x, y: pt.y }], dragging: true, mousePos: pt })
      } else {
        // Check if near first point → close path
        if (pen.points.length >= 2) {
          const first = pen.points[0]
          if (Math.hypot(pt.x - first.x, pt.y - first.y) < 10 / cs_.zoom) {
            commitPenPath(pen.points, true)
            return
          }
        }
        // Add new anchor point
        const newPts = [...pen.points, { x: pt.x, y: pt.y }]
        setPenProgress({ points: newPts, dragging: true, mousePos: pt })
      }
      return
    }

    if (currentTool === 'node') {
      const pd  = pageDataRef.current
      const sel = selectedIdsRef.current
      const pathEl = sel.length === 1
        ? pd.elements.find(el => el.id === sel[0] && el.type === 'path') as PathElement | undefined
        : undefined
      if (pathEl) {
        // Points are in local coordinates; undo the element's rotation on
        // the mouse position so hit-testing matches the rotated display.
        const lp = worldToLocal(pt.x, pt.y, pathEl)
        const nh = hitNode(pathEl, lp.x, lp.y, cs_.zoom)
        if (nh) {
          // Alt-click on an anchor: toggle corner / smooth.
          if (e.altKey && nh.kind === 'anchor') {
            pushHistory()
            const pid = pathEl.id, idx = nh.index
            setPageData(prev => ({ ...prev, elements: prev.elements.map(el =>
              el.id === pid && el.type === 'path' ? toggleAnchorSmooth(el as PathElement, idx) : el) }))
            setNodeSel([nh.index])
            return
          }
          // Shift-click on an anchor: add to / remove from the multi-selection (no drag).
          if (e.shiftKey && nh.kind === 'anchor') {
            setNodeSel(prev => prev.includes(nh.index) ? prev.filter(i => i !== nh.index) : [...prev, nh.index])
            return
          }
          pushHistory()
          // Grabbing an anchor already in the multi-selection keeps the whole set
          // (drag moves them together); anything else selects just this node.
          const cur = nodeSelRef.current
          const group = nh.kind === 'anchor' && cur.includes(nh.index) ? cur : [nh.index]
          if (nh.kind !== 'anchor' || !cur.includes(nh.index)) setNodeSel(nh.kind === 'anchor' ? group : [nh.index])
          dragRef.current = { type: 'node', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
            snapshot: structuredClone(pathEl), nodeHit: nh, nodeGroup: nh.kind === 'anchor' ? group : undefined, breakSym: e.altKey, moved: false }
          return
        }
        // Symmetry clones: grab a node/handle/segment on ANY of the source's clones and
        // redirect the edit onto the SOURCE via the clone's inverse isometry. Point
        // indices are preserved between a source and its clones, so hits map 1:1.
        for (const cl of pd.elements) {
          if (cl.symOf !== pathEl.id || cl.type !== 'path' || !cl.visible) continue
          const clp = worldToLocal(pt.x, pt.y, cl as PathElement)
          const cnh = hitNode(cl as PathElement, clp.x, clp.y, cs_.zoom)
          const cId = symContainerOf(pd.elements, cl.id)
          const cont = cId ? pd.elements.find(e2 => e2.id === cId) : undefined
          const inv = cont && cont.type === 'symmetry' && cl.symIdx != null
            ? symCloneInverse(cont as SymmetryElement, cl.symIdx) : null
          if (!inv) continue
          if (cnh) {
            if (e.altKey && cnh.kind === 'anchor') {
              pushHistory()
              const pid = pathEl.id, idx = cnh.index
              setPageData(prev => ({ ...prev, elements: prev.elements.map(el =>
                el.id === pid && el.type === 'path' ? toggleAnchorSmooth(el as PathElement, idx) : el) }))
              setNodeSel([cnh.index]); return
            }
            if (e.shiftKey && cnh.kind === 'anchor') {
              setNodeSel(prev => prev.includes(cnh.index) ? prev.filter(i => i !== cnh.index) : [...prev, cnh.index]); return
            }
            pushHistory()
            const cur = nodeSelRef.current
            const group = cnh.kind === 'anchor' && cur.includes(cnh.index) ? cur : [cnh.index]
            if (cnh.kind !== 'anchor' || !cur.includes(cnh.index)) setNodeSel(cnh.kind === 'anchor' ? group : [cnh.index])
            dragRef.current = { type: 'node', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
              snapshot: structuredClone(pathEl), nodeHit: cnh, nodeGroup: cnh.kind === 'anchor' ? group : undefined, breakSym: e.altKey, moved: false, symPtInv: inv }
            return
          }
          const nearc = nearestOnPath(cl as PathElement, clp.x, clp.y)
          if (nearc && nearc.d <= 6 / cs_.zoom) {
            pushHistory()
            const pid = pathEl.id, seg = nearc.seg, tt = nearc.t
            setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
              if (el.id !== pid || el.type !== 'path') return el
              const ins = insertAnchor(el as PathElement, seg, tt)
              return { ...ins, points: reflowAuto(ins.points, ins.closed) }
            }) }))
            setNodeSel([nearc.seg + 1]); return
          }
        }
        // Click on a path segment (not on an anchor/handle): insert an anchor.
        const near = nearestOnPath(pathEl, lp.x, lp.y)
        if (near && near.d <= 6 / cs_.zoom) {
          pushHistory()
          const pid = pathEl.id, seg = near.seg, tt = near.t
          setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
            if (el.id !== pid || el.type !== 'path') return el
            const ins = insertAnchor(el as PathElement, seg, tt)
            return { ...ins, points: reflowAuto(ins.points, ins.closed) }
          }) }))
          setNodeSel([near.seg + 1])
          return
        }
      }
      // Direct selection, Illustrator style: no pre-selected path, so we
      // look for an anchor/handle under the cursor on ANY path and
      // grab it immediately (single-gesture edit). Otherwise, clicking the
      // body of a path selects it (its nodes appear); clicking on
      // empty space deselects.
      const sorted = [...pd.elements].sort((a, b) => b.zIndex - a.zIndex)
      for (const el of sorted) {
        if (el.type !== 'path' || !el.visible || el.locked) continue
        const lp = worldToLocal(pt.x, pt.y, el)
        const nh = hitNode(el as PathElement, lp.x, lp.y, cs_.zoom)
        if (nh) {
          pushHistory()
          setSelectedIds([el.id]); setNodeSel([nh.index])
          dragRef.current = { type: 'node', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
            snapshot: structuredClone(el), nodeHit: nh, nodeGroup: nh.kind === 'anchor' ? [nh.index] : undefined, breakSym: e.altKey, moved: false }
          return
        }
      }
      const hitP = sorted.find(el => el.type === 'path' && el.visible && !el.locked && hitTest(el, pt.x, pt.y, cs_.zoom))
      if (hitP) { setSelectedIds([hitP.id]); setNodeSel([]); return }
      // Empty space: drag a marquee to select several nodes at once. Works with a
      // path already in node-edit, or with none - the marquee then picks the
      // topmost path whose nodes fall inside it. A plain click still deselects.
      if (!e.shiftKey) { setNodeSel([]); if (!pathEl) setSelectedIds([]) }
      marqueeRef.current = { x: pt.x, y: pt.y }
      dragRef.current = { type: 'nodemarquee', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y }
      return
    }

    if (currentTool === 'eyedropper') {
      const pd  = pageDataRef.current
      const sorted = [...pd.elements].sort((a, b) => b.zIndex - a.zIndex)
      const src = sorted.find(el => el.visible && hitTest(el, pt.x, pt.y, cs_.zoom))
      const sel = selectedIdsRef.current
      if (src && sel.length) {
        pushHistory()
        setPageData(prev => ({ ...prev, elements: prev.elements.map(el => sel.includes(el.id)
          ? { ...el, fill: structuredClone(src.fill), stroke: src.stroke ? structuredClone(src.stroke) : null } as VectorElement
          : el) }))
      }
      return
    }

    if (currentTool === 'select') {
      const pd  = pageDataRef.current
      const sel = selectedIdsRef.current
      const shift = e.shiftKey
      // Gradient handles take priority (single selection, gradient fill).
      if (sel.length === 1) {
        const el = pd.elements.find(x => x.id === sel[0])
        if (el && (el.fill.type === 'linear-gradient' || el.fill.type === 'radial-gradient')) {
          const gl = gradientLine(el)!
          const tol = 8 / cs_.zoom
          const stops = el.fill.stops
          for (let i = 0; i < stops.length; i++) {
            const px = gl.sx + (gl.ex - gl.sx) * stops[i].position
            const py = gl.sy + (gl.ey - gl.sy) * stops[i].position
            if (Math.hypot(pt.x - px, pt.y - py) <= tol) {
              pushHistory()
              dragRef.current = { type: 'gradient', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, snapshot: { ...el }, gradHandle: i, moved: false }
              return
            }
          }
          if (Math.hypot(pt.x - gl.ex, pt.y - gl.ey) <= tol) {
            pushHistory()
            dragRef.current = { type: 'gradient', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, snapshot: { ...el }, gradHandle: 'end', moved: false }
            return
          }
          if (el.fill.type === 'linear-gradient' && Math.hypot(pt.x - gl.sx, pt.y - gl.sy) <= tol) {
            pushHistory()
            dragRef.current = { type: 'gradient', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, snapshot: { ...el }, gradHandle: 'start', moved: false }
            return
          }
        }
      }
      // Rotation / resize handles (single selection only)
      if (sel.length === 1) {
        const el = pd.elements.find(x => x.id === sel[0])
        if (el) {
          // A container (group/symmetry) uses the whole-pattern ORIENTED box (tilted by
          // the symmetry rotation) and rotates all its leaves as a unit.
          const isCont = isContainer(el)
          // Clone-box proxy: the selection box is drawn on a clicked clone, but its
          // SOURCE is selected. Map the pointer into the source frame so the (source-
          // based) handle hit-tests register on the clone's on-screen handles; the
          // same inverse rides along on the drag so the gesture tracks the cursor.
          let cloneInv: ((x: number, y: number) => { x: number; y: number }) | undefined
          if (!isCont && symBoxCloneRef.current) {
            const pc = pd.elements.find(c => c.id === symBoxCloneRef.current && c.symOf === el.id)
            if (pc && pc.symIdx != null) {
              const cId = symContainerOf(pd.elements, pc.id)
              const cont = cId ? pd.elements.find(e2 => e2.id === cId) : undefined
              if (cont && cont.type === 'symmetry') cloneInv = symCloneInverse(cont as SymmetryElement, pc.symIdx) ?? undefined
            }
          }
          const P = cloneInv ? cloneInv(pt.x, pt.y) : pt
          const ob = isCont ? orientedContainerBox(pd.elements, el) : null
          let rh: { x: number; y: number }, cx: number, cy: number
          if (ob) {
            const ar = (ob.ang * Math.PI) / 180, cc = Math.cos(ar), ss = Math.sin(ar)
            const rot = (lx: number, ly: number) => ({ x: ob.px + cc * (lx - ob.px) - ss * (ly - ob.py), y: ob.py + ss * (lx - ob.px) + cc * (ly - ob.py) })
            rh = rot(ob.lx + ob.lw / 2, ob.ly - 22 / cs_.zoom)
            const ctr = rot(ob.lx + ob.lw / 2, ob.ly + ob.lh / 2)
            cx = ctr.x; cy = ctr.y
          } else {
            const bb = elBBox(el)
            rh = rotateHandlePos(bb, cs_.zoom)
            cx = bb.x + bb.w / 2; cy = bb.y + bb.h / 2
          }
          // A rotated single object draws its box + handles in its OWN rotated frame;
          // un-rotate the pointer into that frame so hit-tests match what's on screen.
          // (Containers already express handles in world coords via `rot()`, so hp === pt.)
          const rotDeg = isCont ? 0 : (el.rotation || 0)
          const hp = rotDeg
            ? ((): { x: number; y: number } => {
                const a = (-rotDeg * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
                const dx = P.x - cx, dy = P.y - cy
                return { x: cx + c * dx - s * dy, y: cy + s * dx + c * dy }
              })()
            : P
          // The selection box (incl. the rotate handle) is drawn as the SOURCE's box
          // under the clone's forward isometry; the pointer is pre-mapped by the inverse
          // (`P`/`hp`), so the standard source-frame hit-test lands on every handle.
          if (Math.hypot(hp.x - rh.x, hp.y - rh.y) <= 9 / cs_.zoom) {
            pushHistory()
            if (isCont) {
              const ids = expandUnitForMove(pd.elements, [el.id])
              const rotates = pd.elements.filter(x => ids.includes(x.id)).map(x => structuredClone(x))
              dragRef.current = { type: 'rotate', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
                rotates, cx, cy, startAng: Math.atan2(pt.y - cy, pt.x - cx) * 180 / Math.PI, moved: false }
              return
            }
            dragRef.current = { type: 'rotate', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
              snapshot: { ...el }, cx, cy, startRot: el.rotation, startAng: Math.atan2(P.y - cy, P.x - cx) * 180 / Math.PI, moved: false, symPtInv: cloneInv }
            return
          }
          if (isCont && ob) {
            // Resize handles on the (possibly tilted) container box → scale the subtree.
            const ar = (ob.ang * Math.PI) / 180, cc = Math.cos(ar), ss = Math.sin(ar)
            const rot = (lx: number, ly: number) => ({ x: ob.px + cc * (lx - ob.px) - ss * (ly - ob.py), y: ob.py + ss * (lx - ob.px) + cc * (ly - ob.py) })
            const locals: [number, number][] = [
              [ob.lx, ob.ly], [ob.lx + ob.lw / 2, ob.ly], [ob.lx + ob.lw, ob.ly],
              [ob.lx, ob.ly + ob.lh / 2], [ob.lx + ob.lw, ob.ly + ob.lh / 2],
              [ob.lx, ob.ly + ob.lh], [ob.lx + ob.lw / 2, ob.ly + ob.lh], [ob.lx + ob.lw, ob.ly + ob.lh],
            ]
            for (let hi = 0; hi < locals.length; hi++) {
              const w = rot(locals[hi][0], locals[hi][1])
              if (Math.hypot(pt.x - w.x, pt.y - w.y) <= 7 / cs_.zoom) {
                pushHistory()
                const ids = expandUnitForMove(pd.elements, [el.id])
                const scales = pd.elements.filter(x => ids.includes(x.id)).map(x => structuredClone(x))
                dragRef.current = { type: 'resize', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
                  scales, resizeCtx: { px: ob.px, py: ob.py, ang: ob.ang, lx: ob.lx, ly: ob.ly, lw: ob.lw, lh: ob.lh, handle: hi }, moved: false }
                return
              }
            }
          } else if (!isCont) {
          // Corner-radius handle (rect + roundable shapes) - priority over resize handles.
          if (el.type === 'rect' || (el.type === 'path' && isRoundableShape((el as PathElement).shape))) {
            const rh = radiusHandleLocal(el, cs_.zoom)
            if (rh) {
              const lp = toElementLocal(el, P.x, P.y)
              if (Math.hypot(lp.x - rh.hx, lp.y - rh.hy) <= 8 / cs_.zoom) {
                pushHistory()
                dragRef.current = { type: 'radius', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, snapshot: { ...el }, moved: false, symPtInv: cloneInv }
                return
              }
            }
          }
          const hi = hitHandle(el, hp.x, hp.y, cs_.zoom)
          if (hi >= 0) {
            pushHistory()
            // Paths: resize relative to the TRUE curve bbox (where the handles
            // are drawn) - stored x/y/w/h can be stale anchors-only on old docs.
            const snapBox = el.type === 'path' ? { ...el, ...elBBox(el) } : { ...el }
            dragRef.current = { type: 'resize', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, handleIdx: hi, snapshot: snapBox,
              snapTg: snapTargets(pd, new Set([el.id])), moved: false, symPtInv: cloneInv }
            return
          }
          }
        }
      }
      // Grab an existing guide (unless locked) - takes priority over elements.
      if (guidesOnRef.current && !guidesLockedRef.current && pd.guides?.length) {
        const thr = 5 / cs_.zoom
        const g = [...pd.guides].reverse().find(g =>
          g.type === 'v' ? Math.abs(pt.x - g.position) <= thr : Math.abs(pt.y - g.position) <= thr)
        if (g) {
          pushHistory()
          dragRef.current = { type: 'guide', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, guideId: g.id, guideType: g.type, moved: false }
          return
        }
      }
      const sorted = renderLeaves(pd.elements).map(o => o.el).reverse()   // top-most first
      // Symmetry clones are locked but still grab their container (whole pattern is
      // one transformable object) - so they're hittable for selection.
      const hit = sorted.find(el => (!effLocked(pd.elements, el) || !!el.symOf) && hitTest(el, pt.x, pt.y, cs_.zoom))
      // Clicking an object inside a container selects ONLY that object (not the whole
      // container). A symmetry clone grabs its editable source instead (the pattern
      // follows live). Selecting a whole container is done from the layers panel.
      const groupMates = (id: string) => {
        const el = pd.elements.find(e => e.id === id)
        return el?.symOf ? [el.symOf] : [id]
      }
      // A container UNIT is already selected and we grabbed something inside it →
      // drag the WHOLE unit (double-click to drill into a child instead).
      if (hit && !shift && sel.length === 1) {
        const only = pd.elements.find(e => e.id === sel[0])
        if (only && isContainer(only) && descendantIds(pd.elements, only.id).has(hit.id)) {
          pushHistory()
          const moveIds = expandUnitForMove(pd.elements, [only.id])
          const moves = pd.elements.filter(el => moveIds.includes(el.id)).map(el => structuredClone(el))
          dragRef.current = { type: 'move', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, moves,
            snapTg: snapTargets(pd, new Set(moveIds)), moved: false }
          return
        }
      }
      if (hit) {
        let nextSel = sel
        const hitGroup = groupMates(hit.id)
        // Draw the selection box on the clicked clone (its source is what's selected).
        setSymBoxClone(hit.symOf && hit.symIdx != null ? hit.id : null)
        if (shift) {
          nextSel = sel.includes(hit.id) ? sel.filter(i => !hitGroup.includes(i)) : [...sel, ...hitGroup]
          nextSel = Array.from(new Set(nextSel))
          setSelectedIds(nextSel)
        } else if (!sel.includes(hit.id)) {
          nextSel = hitGroup; setSelectedIds(nextSel)
        }
        pushHistory()
        if (e.altKey) {
          // Alt-drag duplicates the selection and drags the copies (Illustrator).
          const src = pd.elements.filter(el => nextSel.includes(el.id))
          const clones = src.map(el => cloneEl(el))
          setPageData(prev => ({ ...prev, elements: [...prev.elements, ...clones.map((c, i) => ({ ...c, zIndex: prev.elements.length + i }))] }))
          const cloneIds = clones.map(c => c.id)
          setSelectedIds(cloneIds)
          dragRef.current = { type: 'move', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y,
            moves: clones.map(c => structuredClone(c)), dupIds: cloneIds, origIds: nextSel,
            snapTg: snapTargets(pd, new Set(cloneIds)), moved: false }
        } else {
          // Container unit selection ([containerId]) cascades the move to its source
          // leaves (clones regenerate). A grabbed clone maps the pointer to its source
          // frame so it follows the cursor while the whole pattern moves symmetrically.
          const moveIds = expandUnitForMove(pd.elements, nextSel)
          const moves = pd.elements.filter(el => moveIds.includes(el.id)).map(el => structuredClone(el))
          let symPtInv: ((x: number, y: number) => { x: number; y: number }) | undefined
          let ax = pt.x, ay = pt.y
          if (hit.symOf && hit.symIdx != null) {
            const cId = symContainerOf(pd.elements, hit.id)
            const cont = cId ? pd.elements.find(e => e.id === cId) : undefined
            if (cont && cont.type === 'symmetry') {
              const inv = symCloneInverse(cont as SymmetryElement, hit.symIdx)
              if (inv) { symPtInv = inv; const a = inv(pt.x, pt.y); ax = a.x; ay = a.y }
            }
          }
          dragRef.current = { type: 'move', startX: e.clientX, startY: e.clientY, canvasX: ax, canvasY: ay, moves,
            snapTg: snapTargets(pd, new Set(moveIds)), moved: false, symPtInv }
        }
      } else {
        if (!shift) setSelectedIds([])
        marqueeRef.current = { x: pt.x, y: pt.y }
        dragRef.current = { type: 'marquee', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y }
      }
      return
    }

    if (currentTool === 'text') {
      const pd = pageDataRef.current
      const te: TextElement = {
        id: newId(), type: 'text', name: t('apex_text_name'),
        x: pt.x, y: pt.y, w: 10, h: 10, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: pd.elements.length,
        fill: { type: 'solid', color: '#1a1a1a', opacity: 100 }, stroke: null,
        text: t('apex_text_default'), fontSize: 32, fontFamily: 'Inter', fontWeight: 400, italic: false, align: 'left',
      }
      const m = measureText(te); te.w = m.w; te.h = m.h
      pushHistory()
      setPageData(prev => ({ ...prev, elements: [...prev.elements, te] }))
      setSelectedIds([te.id])
      setTool('select')
      return
    }

    if (['rect','ellipse','line','shape'].includes(currentTool)) {
      const pd = pageDataRef.current
      // New shapes inherit the active fill/stroke colours from the tool-rail swatches.
      const paintFill = { type: 'solid' as const, color: curFillRef.current, opacity: 100 }
      const paintStroke = { color: curStrokeRef.current, opacity: 100, width: 2, dashArray: [] }
      const base = {
        id: newId(), x: pt.x, y: pt.y, w: 0, h: 0,
        rotation: 0, visible: true, locked: false, opacity: 100,
        zIndex: pd.elements.length, fill: paintFill, stroke: paintStroke,
      }
      const entry = curShapeRef.current
      let newEl: VectorElement
      if (currentTool === 'rect') {
        // Rounded-rect preset from the shape picker carries a default radius.
        const cr = entry.tool === 'rect' ? (entry.cr ?? 0) : 0
        newEl = { ...base, type: 'rect', name: t(cr > 0 ? 'apex_shape_roundrect' : 'apex_rectangle'), cornerRadius: cr } as VectorElement
      } else if (currentTool === 'ellipse') {
        newEl = { ...base, type: 'ellipse', name: t('apex_ellipse') } as VectorElement
      } else if (currentTool === 'shape') {
        const kind = entry.meta?.shape
        const params = entry.meta?.params
          ?? (kind && SHAPE_DEFS[kind as LibShape] ? defaultShapeParams(kind as LibShape) : undefined)
        // Open shapes (e.g. spiral) are strokes only → no fill.
        newEl = { ...base, type: 'path', name: t(entry.nameKey),
          fill: entry.open ? { type: 'none' } : paintFill,
          points: [{ x: pt.x, y: pt.y }], closed: !entry.open,
          ...(entry.meta ?? {}), ...(params ? { params } : {}) } as VectorElement
      } else {
        newEl = { ...base, type: 'path', name: t('apex_line'),
          fill: { type: 'none' },
          points: [{ x: pt.x, y: pt.y }], closed: false } as VectorElement
      }
      pushHistory()
      dragRef.current = { type: 'create', startX: e.clientX, startY: e.clientY, canvasX: pt.x, canvasY: pt.y, newEl, shape: currentTool, moved: false }
      setPageData(prev => ({ ...prev, elements: [...prev.elements, newEl] }))
      setSelectedIds([newEl.id])
    }
  }, [commitPenPath, t, pushHistory, activeSymContext])

  const onMouseMove = useCallback((e: React.MouseEvent) => {
    const cs_         = csRef.current
    const currentTool = toolRef.current
    // Ignore secondary pointers while a drag is in progress (palm rejection).
    const movePid = (e as React.PointerEvent).pointerId
    if (dragRef.current && activePtrRef.current != null && movePid !== undefined && movePid !== activePtrRef.current) return

    if (currentTool === 'pen') {
      const pen = penRef.current
      if (!pen) return
      const canvas = canvasRef.current!
      const pt = toCanvas(e, canvas.getBoundingClientRect(), cs_)

      if (pen.dragging && pen.points.length > 0) {
        const pts  = pen.points.map((p, i) => i === pen.points.length - 1 ? { ...p } : p)
        const last = pts[pts.length - 1]
        const dx = pt.x - last.x, dy = pt.y - last.y
        if (Math.hypot(dx, dy) > 1 / cs_.zoom) {
          last.hOut = [dx, dy]
          last.hIn  = [-dx, -dy]
        }
        setPenProgress({ ...pen, points: pts, mousePos: pt })
      } else {
        setPenProgress({ ...pen, mousePos: pt })
      }
      return
    }

    // Hover readout: when idle over a selected object's corner, show its interior angle
    // until the pointer leaves it. Skip while a gesture is active or a marquee is open.
    if (!dragRef.current && (currentTool === 'select' || currentTool === 'node')) {
      const canvasH = canvasRef.current
      const sel = selectedIdsRef.current
      let next: { x: number; y: number; deg: number; a1: number; a2: number } | null = null
      if (canvasH && sel.length) {
        const pt = toCanvas(e, canvasH.getBoundingClientRect(), cs_)
        const thr = 16 / cs_.zoom
        let best = thr
        const pd = pageDataRef.current
        // Inspect the selected objects AND their symmetry clones (selecting a clone puts
        // its SOURCE in `sel`, so hovering a clone also reads out - angles are isometry-
        // invariant, only the vertex positions differ).
        const targets: VectorElement[] = []
        for (const id of sel) {
          const el = pd.elements.find(x => x.id === id)
          if (!el || isContainer(el)) continue
          targets.push(el)
          for (const c of pd.elements) if (c.symOf === id && !isContainer(c)) targets.push(c)
        }
        for (const el of targets) {
          for (const cn of elCornerAngles(el)) {
            const d = Math.hypot(pt.x - cn.x, pt.y - cn.y)
            if (d < best) { best = d; next = cn }
          }
        }
      }
      const cur = hoverAngleRef.current
      const same = !!cur && !!next && cur.x === next.x && cur.y === next.y && cur.deg === next.deg
      if (!same && (cur || next)) setHoverAngle(next)
    }

    const drag = dragRef.current
    if (!drag) return
    const canvas = canvasRef.current!
    const rect   = canvas.getBoundingClientRect()

    if (drag.type === 'pan') {
      setCs(prev => ({ ...prev, panX: drag.canvasX + (e.clientX - drag.startX), panY: drag.canvasY + (e.clientY - drag.startY) }))
      return
    }

    if (drag.type === 'symcenter') {
      // Move the live-symmetry centre: attached sources update live (the
      // reconciler re-derives their clones); the drawing-mode centre is view state.
      const rect2 = canvasRef.current!.getBoundingClientRect()
      const pt2 = toCanvas(e, rect2, csRef.current)
      const targets = drag.symTargets ?? []
      if (targets.length) {
        const set = new Set(targets)   // symmetry container ids
        setPageData(prev => ({ ...prev, elements: prev.elements.map(el =>
          set.has(el.id) && el.type === 'symmetry' ? { ...el, cx: pt2.x, cy: pt2.y } as VectorElement : el) }))
      } else {
        setSymCenter({ x: pt2.x, y: pt2.y })
      }
      return
    }

    // Freehand capture - stabilize + min-distance filter, repaint via tick.
    // Coalesced pointer events give the full high-frequency stylus trail
    // (a tablet reports 200+ Hz; React only delivers one event per frame).
    if (drag.type === 'freehand') {
      const fh = freehandRef.current
      if (!fh) return
      const ne = (e as React.PointerEvent).nativeEvent as PointerEvent
      const coalesced = typeof ne.getCoalescedEvents === 'function' ? ne.getCoalescedEvents() : []
      const events: { clientX: number; clientY: number; pressure: number; timeStamp: number }[] =
        coalesced.length ? coalesced : [ne]
      let added = false
      for (const ev of events) {
        const pt = toCanvas(ev, rect, cs_)
        const sm = fh.stab.feed(pt.x, pt.y, cs_.zoom)
        const last = fh.samples[fh.samples.length - 1]
        if (Math.hypot(sm.x - last.x, sm.y - last.y) >= 0.75 / cs_.zoom) {
          fh.samples.push({
            x: sm.x, y: sm.y,
            t: ev.timeStamp || performance.now(),
            p: fh.pen ? (ev.pressure || last.p || 0.5) : undefined,
          })
          added = true
        }
      }
      if (added) setFreehandTick(tk => tk + 1)
      return
    }

    if (drag.type === 'newguide') {
      const pt = toCanvas(e, rect, cs_)
      setTempGuide({ type: drag.guideType!, position: drag.guideType === 'v' ? pt.x : pt.y })
      return
    }
    if (drag.type === 'guide') {
      const pt = toCanvas(e, rect, cs_)
      drag.moved = true
      const gid = drag.guideId!
      const pos = Math.round(drag.guideType === 'v' ? pt.x : pt.y)
      setPageData(prev => ({ ...prev, guides: (prev.guides ?? []).map(g => g.id === gid ? { ...g, position: pos } : g) }))
      return
    }

    if (drag.type === 'viewrotate') {
      const ccx = drag.cx!, ccy = drag.cy!
      const ang = Math.atan2(e.clientY - rect.top - ccy, e.clientX - rect.left - ccx)
      let rot = (drag.startRot ?? 0) + (ang - (drag.startAng ?? 0))
      if (e.shiftKey) rot = Math.round(rot / (Math.PI / 12)) * (Math.PI / 12)  // snap 15°
      // Keep the world point under the viewport centre fixed while rotating:
      // pan = C − R(rot)·(zoom · w0)
      setCs(prev => {
        const c = Math.cos(rot), s = Math.sin(rot), z = prev.zoom
        const wx = drag.w0x! * z, wy = drag.w0y! * z
        return { ...prev, rot, panX: ccx - (c * wx - s * wy), panY: ccy - (s * wx + c * wy) }
      })
      return
    }

    // Canvas-space delta (rotation-aware: undo the view rotation on the drag vector).
    const sdx = e.clientX - drag.startX, sdy = e.clientY - drag.startY
    let dx: number, dy: number
    if (cs_.rot) {
      const c = Math.cos(-cs_.rot), s = Math.sin(-cs_.rot)
      dx = (c * sdx - s * sdy) / cs_.zoom
      dy = (s * sdx + c * sdy) / cs_.zoom
    } else {
      dx = sdx / cs_.zoom
      dy = sdy / cs_.zoom
    }
    if (Math.abs(sdx) > 2 || Math.abs(sdy) > 2) drag.moved = true

    if (drag.type === 'marquee' || drag.type === 'nodemarquee') {
      const o = marqueeRef.current!; const pt = toCanvas(e, rect, cs_)
      const m = { x: Math.min(o.x, pt.x), y: Math.min(o.y, pt.y), w: Math.abs(pt.x - o.x), h: Math.abs(pt.y - o.y) }
      marqueeRectRef.current = m
      setMarquee(m)
      return
    }
    // Unit rotation of a container (group/symmetry): spin every source leaf around
    // the pivot; a symmetry container also turns its frame so the pattern stays rigid.
    if (drag.type === 'rotate' && drag.rotates && drag.cx != null) {
      const pt = toCanvas(e, rect, cs_)
      let delta = Math.atan2(pt.y - drag.cy!, pt.x - drag.cx) * 180 / Math.PI - drag.startAng!
      if (e.shiftKey) delta = Math.round(delta / 15) * 15
      const px = drag.cx, py = drag.cy!
      const byId = new Map(drag.rotates.map(s => [s.id, s]))
      const norm = (a: number) => (((a % 360) + 360) % 360)
      drag.moved = true
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        const snap = byId.get(el.id); if (!snap) return el
        // Symmetry sub/container: spin its frame (centre revolves + axis angle turns).
        if (snap.type === 'symmetry') return { ...rotateContainerFrame(snap as SymmetryElement, px, py, delta), zIndex: el.zIndex }
        // Group sub/container: accumulate its frame angle so its oriented box tilts
        // (its leaves are rotated separately as part of the same set).
        if (snap.type === 'group') return { ...el, rotation: norm(snap.rotation + delta) } as VectorElement
        return { ...rotateElementAround(snap, px, py, delta), zIndex: el.zIndex } as VectorElement
      }) }))
      return
    }
    if (drag.type === 'rotate' && drag.snapshot && drag.cx != null) {
      let pt = toCanvas(e, rect, cs_)
      if (drag.symPtInv) pt = drag.symPtInv(pt.x, pt.y)   // grabbed a clone's rotate handle
      const delta = Math.atan2(pt.y - drag.cy!, pt.x - drag.cx) * 180 / Math.PI - drag.startAng!
      let rot = drag.startRot! + delta
      if (e.shiftKey) rot = Math.round(rot / 15) * 15
      const id = drag.snapshot.id
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => el.id === id ? { ...el, rotation: Math.round(rot) } as VectorElement : el) }))
      return
    }
    if (drag.type === 'node' && drag.snapshot && drag.nodeHit) {
      const snap = drag.snapshot as PathElement
      const nh   = drag.nodeHit
      const ptw0 = toCanvas(e, rect, cs_)
      // Grabbed a symmetry clone's node: map the pointer through the clone's inverse
      // isometry into the SOURCE's world frame, so editing the clone edits the source.
      const ptw  = drag.symPtInv ? drag.symPtInv(ptw0.x, ptw0.y) : ptw0
      // Mouse in the element's LOCAL frame (undoes its rotation about the
      // snapshot pivot, which stays fixed during the gesture).
      const pt   = worldToLocal(ptw.x, ptw.y, snap)
      const sp   = snap.points[nh.index]
      // Group move: shift every selected anchor by the same local delta.
      const group = nh.kind === 'anchor' ? (drag.nodeGroup ?? [nh.index]) : []
      const gset  = new Set(group)
      const gdx   = pt.x - sp.x, gdy = pt.y - sp.y
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        if (el.id !== snap.id || el.type !== 'path') return el
        const pts = (el as PathElement).points.map((p, i) => {
          if (nh.kind === 'anchor' && gset.has(i)) {
            // Move the anchor by the drag delta; handles are relative, so they follow.
            const s = snap.points[i]
            return { ...p, x: s.x + gdx, y: s.y + gdy }
          }
          if (i !== nh.index) return p
          if (nh.kind === 'anchor') {
            return { ...p, x: pt.x, y: pt.y }
          }
          const h: [number, number] = [pt.x - sp.x, pt.y - sp.y]
          const next = { ...p, [nh.kind === 'in' ? 'hIn' : 'hOut']: h } as PathPoint
          delete next.auto   // manually tugging a handle turns an auto node into a manual one
          const oppKey = nh.kind === 'in' ? 'hOut' : 'hIn'
          const oppSnap = sp[oppKey]
          // Keep the tangent colinear ONLY while the node is a smooth node (its two
          // handles were already colinear) and Alt is not held. We mirror the
          // DIRECTION but preserve the opposite handle's OWN length - so the two
          // sides can differ (asymmetric smooth). Alt, or an already-broken (cusp)
          // node, leaves the opposite handle fully independent.
          if (oppSnap && !drag.breakSym && handlesColinear(sp.hIn, sp.hOut)) {
            const hl = Math.hypot(h[0], h[1]) || 1
            const ol = Math.hypot(oppSnap[0], oppSnap[1])
            next[oppKey] = [(-h[0] / hl) * ol, (-h[1] / hl) * ol]
          }
          return next
        })
        // Auto-smooth anchors re-derive their handles from the moved neighbours.
        const rpts = reflowAuto(pts, (el as PathElement).closed)
        // Rotated shape: keeping the snapshot bbox freezes the rotation pivot
        // during the drag (otherwise it would drift and the shape would jump). Otherwise
        // recompute the bbox so transform/selection stay accurate.
        if (snap.rotation) {
          return { ...el, points: rpts, x: snap.x, y: snap.y, w: snap.w, h: snap.h } as VectorElement
        }
        const bb = pathBounds(rpts, (el as PathElement).closed)
        return { ...el, points: rpts, x: bb.x, y: bb.y, w: bb.w, h: bb.h } as VectorElement
      }) }))
      return
    }
    if (drag.type === 'gradient' && drag.snapshot) {
      const snap = drag.snapshot
      const gl = gradientLine(snap)
      if (!gl) return
      const ptw = toCanvas(e, rect, cs_)
      const id = snap.id
      drag.moved = true
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        if (el.id !== id) return el
        const f = el.fill
        if (f.type !== 'linear-gradient' && f.type !== 'radial-gradient') return el
        if (drag.gradHandle === 'end' || drag.gradHandle === 'start') {
          let ang = Math.atan2(ptw.y - gl.cy, ptw.x - gl.cx) * 180 / Math.PI
          if (drag.gradHandle === 'start') ang += 180
          if (e.shiftKey) ang = Math.round(ang / 15) * 15
          return { ...el, fill: { ...f, angle: Math.round(ang) } } as VectorElement
        }
        const idx = drag.gradHandle as number
        const vx = gl.ex - gl.sx, vy = gl.ey - gl.sy
        const len2 = vx * vx + vy * vy || 1
        let tpos = ((ptw.x - gl.sx) * vx + (ptw.y - gl.sy) * vy) / len2
        tpos = Math.max(0, Math.min(1, tpos))
        const stops = f.stops.map((s, i) => i === idx ? { ...s, position: tpos } : s)
        return { ...el, fill: { ...f, stops } } as VectorElement
      }) }))
      return
    }
    if (drag.type === 'move' && drag.moves) {
      const moves = drag.moves
      // Grabbed a symmetry clone: map the canvas delta into the source's frame so the
      // source moves by the inverse rotation/reflection - the grabbed clone then tracks
      // the cursor exactly while every sibling clone follows symmetrically.
      if (drag.symPtInv) {
        const o = drag.symPtInv(0, 0), p = drag.symPtInv(dx, dy)
        dx = p.x - o.x; dy = p.y - o.y
      }
      // Shift constrains the move to the dominant axis.
      let mdx = dx, mdy = dy
      if (e.shiftKey) { if (Math.abs(mdx) >= Math.abs(mdy)) mdy = 0; else mdx = 0 }
      let ndx = mdx, ndy = mdy
      const vx: SnapGuide[] = [], hy: SnapGuide[] = []
      const base = selBBox(moves)
      let snapTg: { xs: SnapCand[]; ys: SnapCand[] } | null = null
      // Holding Ctrl (⌘) suspends magnetism for the duration of the drag.
      const snapSuspended = e.ctrlKey || e.metaKey
      if (base && !e.altKey && !snapSuspended) {
        if (snapOnRef.current) {
          // Snap targets were computed once at drag start (they don't change
          // while dragging) - recomputing per mousemove was O(n) wasted work.
          snapTg = drag.snapTg ?? snapTargets(pageDataRef.current, new Set(moves.map(m => m.id)))
          const thr = SNAP_PX / cs_.zoom
          const mx = base.x + mdx, my = base.y + mdy
          const sx = bestSnap([mx, mx + base.w / 2, mx + base.w], snapTg.xs, thr)
          const sy = bestSnap([my, my + base.h / 2, my + base.h], snapTg.ys, thr)
          if (sx) ndx += sx.delta
          if (sy) ndy += sy.delta
          // Now that the final offset is known, build guides with the snapped box
          // so the distance indicator measures the real gap to the neighbour.
          const moved: SnapBox = { x: base.x + ndx, y: base.y + ndy, w: base.w, h: base.h }
          if (sx) vx.push(snapGuideFor('x', sx.coord, moved, snapTg.xs))
          if (sy) hy.push(snapGuideFor('y', sy.coord, moved, snapTg.ys))
        }
        if (gridOnRef.current) {
          // Snap the top-left corner to the grid when no smart guide claimed the axis.
          if (!vx.length) ndx = Math.round((base.x + mdx) / gridSize) * gridSize - base.x
          if (!hy.length) ndy = Math.round((base.y + mdy) / gridSize) * gridSize - base.y
        }
        // TANGENT snap: a single moved object KISSES a nearby outline (curve/edge). It
        // refines the axis snaps and yields a contact marker.
        let touch: { x: number; y: number } | null = null
        if (snapOnRef.current && moves.length === 1 && !e.altKey) {
          const ts = tangentSnap(pageDataRef.current, moves[0], ndx, ndy, new Set([moves[0].id]), SNAP_PX / cs_.zoom)
          if (ts) { ndx += ts.dx; ndy += ts.dy; touch = { x: ts.tx, y: ts.ty } }
        }
        snapTouchRef.current = touch
        setSnapTouch(touch)
      } else if (snapTouchRef.current) {
        // Snapping off/suspended → drop any lingering tangent marker.
        snapTouchRef.current = null; setSnapTouch(null)
      }
      setGuides({ vx, hy })
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        const snap = moves.find(m => m.id === el.id)
        return snap ? translateEl(snap, ndx, ndy) : el
      }) }))
      return
    }
    if (drag.type === 'create' && drag.newEl) {
      const { canvasX: ox, canvasY: oy } = drag
      const pt = toCanvas(e, rect, cs_)
      const shape = drag.shape
      // Shift constrains: square/circle for shapes, 45° increments for lines.
      let px2 = pt.x, py2 = pt.y
      if (e.shiftKey) {
        if (shape === 'line') {
          const ang = Math.atan2(pt.y - oy, pt.x - ox)
          const snap = Math.round(ang / (Math.PI / 4)) * (Math.PI / 4)
          const len = Math.hypot(pt.x - ox, pt.y - oy)
          px2 = ox + Math.cos(snap) * len
          py2 = oy + Math.sin(snap) * len
        } else {
          const ddx = pt.x - ox, ddy = pt.y - oy
          const m = Math.max(Math.abs(ddx), Math.abs(ddy))
          px2 = ox + (ddx < 0 ? -m : m)
          py2 = oy + (ddy < 0 ? -m : m)
        }
      }
      // Alt draws from the centre outwards.
      let x: number, y: number, w: number, h: number
      if (e.altKey && shape !== 'line') {
        w = Math.abs(px2 - ox) * 2; h = Math.abs(py2 - oy) * 2
        x = ox - w / 2; y = oy - h / 2
      } else {
        x = Math.min(ox, px2); y = Math.min(oy, py2)
        w = Math.abs(px2 - ox); h = Math.abs(py2 - oy)
      }
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        if (el.id !== drag.newEl!.id) return el
        if (el.type === 'path') {
          const pe = el as PathElement
          // Parametric shapes regenerate from their metadata + the drag box.
          const points = shape === 'line' ? [{ x: ox, y: oy }, { x: px2, y: py2 }]
                       : pe.shape         ? regenShapePoints({ ...pe, x, y, w, h })
                       :                    pe.points
          return { ...el, x, y, w, h, points } as VectorElement
        }
        return { ...el, x, y, w, h }
      }) }))
      return
    }
    if (drag.type === 'radius' && drag.snapshot) {
      const snap = drag.snapshot
      const g = radiusHandleGeom(snap)
      if (g) {
        // Project the pointer (in the element's local frame) onto the handle axis;
        // that distance is the new corner radius, clamped so fillets never overlap.
        let pt = toCanvas(e, rect, cs_)
        if (drag.symPtInv) pt = drag.symPtInv(pt.x, pt.y)   // grabbed a clone's radius handle
        const lp = toElementLocal(snap, pt.x, pt.y)
        const proj = (lp.x - g.ox) * g.ux + (lp.y - g.oy) * g.uy
        const newR = Math.round(Math.max(0, Math.min(proj, g.maxR)))
        setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
          if (el.id !== snap.id) return el
          if (el.type === 'rect') return ({ ...el, cornerRadius: newR, corners: undefined }) as VectorElement
          const pe = el as PathElement
          const params = { ...(pe.params ?? {}), cornerRadius: newR }
          return ({ ...pe, params, points: regenShapePoints({ ...pe, params }) }) as VectorElement
        }) }))
        drag.moved = true
      }
      return
    }
    // Container unit resize: scale the whole subtree by dragging the (tilted) box.
    if (drag.type === 'resize' && drag.scales && drag.resizeCtx) {
      const R = drag.resizeCtx
      const ptw = toCanvas(e, rect, cs_)
      // Pointer into the box's local (un-rotated) frame.
      const ar = (R.ang * Math.PI) / 180, c = Math.cos(ar), s = Math.sin(ar)
      const ldx = ptw.x - R.px, ldy = ptw.y - R.py
      const lpx = R.px + c * ldx + s * ldy, lpy = R.py - s * ldx + c * ldy
      const H = R.handle
      let nlw = R.lw, nlh = R.lh
      if ([0, 3, 5].includes(H)) { const rgt = R.lx + R.lw; nlw = rgt - lpx }
      else if ([2, 4, 7].includes(H)) { nlw = lpx - R.lx }
      if ([0, 1, 2].includes(H)) { const bot = R.ly + R.lh; nlh = bot - lpy }
      else if ([5, 6, 7].includes(H)) { nlh = lpy - R.ly }
      if (Math.abs(nlw) < 1) nlw = nlw < 0 ? -1 : 1
      if (Math.abs(nlh) < 1) nlh = nlh < 0 ? -1 : 1
      let sx = nlw / R.lw, sy = nlh / R.lh
      // Shift locks the aspect ratio on corner handles - uniform scale about the
      // fixed corner, exactly like plain objects (largest axis wins, flip preserved).
      if (e.shiftKey && [0, 2, 5, 7].includes(H)) {
        const m = Math.max(Math.abs(sx), Math.abs(sy))
        sx = (sx < 0 ? -1 : 1) * m
        sy = (sy < 0 ? -1 : 1) * m
      }
      // Anchor = the fixed opposite corner (local coords); mid-handles keep their axis.
      const ax = [0, 3, 5].includes(H) ? R.lx + R.lw : R.lx
      const ay = [0, 1, 2].includes(H) ? R.ly + R.lh : R.ly
      const byId = new Map(drag.scales.map(sn => [sn.id, sn]))
      drag.moved = true
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        const sn = byId.get(el.id); if (!sn) return el
        return { ...scaleElementInFrame(sn, R.px, R.py, R.ang, ax, ay, sx, sy), zIndex: el.zIndex } as VectorElement
      }) }))
      return
    }
    if (drag.type === 'resize' && drag.snapshot && drag.handleIdx !== undefined) {
      const snap = drag.snapshot
      const hi   = drag.handleIdx
      // Grabbed a clone's resize handle: map the canvas delta into the source frame
      // (undo the clone's reflection/rotation) so the source scales as expected.
      if (drag.symPtInv) { const o = drag.symPtInv(0, 0), p = drag.symPtInv(dx, dy); dx = p.x - o.x; dy = p.y - o.y }
      let { x, y, w, h } = snap
      const left = [0, 3, 5].includes(hi), right = [2, 4, 7].includes(hi)
      const top  = [0, 1, 2].includes(hi), bottom = [5, 6, 7].includes(hi)
      // A rotated box is edited in its OWN local frame: un-rotate the drag vector so
      // dragging a handle grows the box along the (visually) expected edge.
      const rotDeg = (snap as VectorElement).rotation || 0
      let ldx = dx, ldy = dy
      if (rotDeg) { const a = (-rotDeg * Math.PI) / 180, rc = Math.cos(a), rs = Math.sin(a); ldx = rc * dx - rs * dy; ldy = rs * dx + rc * dy }
      // Snap the dragged edge to nearby targets (object/artboard/guide alignment).
      // World-axis snapping only makes sense for an un-rotated box.
      let ndx = ldx, ndy = ldy
      const vx: SnapGuide[] = [], hy: SnapGuide[] = []
      if (snapOnRef.current && !e.altKey && !rotDeg) {
        const tg = drag.snapTg ?? snapTargets(pageDataRef.current, new Set([snap.id]))
        const thr = SNAP_PX / cs_.zoom
        if (left)   { const s = bestSnap([snap.x + dx], tg.xs, thr); if (s) { ndx += s.delta; vx.push({ coord: s.coord }) } }
        if (right)  { const s = bestSnap([snap.x + snap.w + dx], tg.xs, thr); if (s) { ndx += s.delta; vx.push({ coord: s.coord }) } }
        if (top)    { const s = bestSnap([snap.y + dy], tg.ys, thr); if (s) { ndy += s.delta; hy.push({ coord: s.coord }) } }
        if (bottom) { const s = bestSnap([snap.y + snap.h + dy], tg.ys, thr); if (s) { ndy += s.delta; hy.push({ coord: s.coord }) } }
      }
      setGuides({ vx, hy })
      if (left)   { x = snap.x + ndx; w = snap.w - ndx }
      if (right)  { w = snap.w + ndx }
      if (top)    { y = snap.y + ndy; h = snap.h - ndy }
      if (bottom) { h = snap.h + ndy }
      // Shift keeps the original aspect ratio (corner handles only).
      const corner = (left || right) && (top || bottom)
      if (e.shiftKey && corner && snap.w > 0 && snap.h > 0) {
        const s = Math.max(w / snap.w, h / snap.h)
        w = snap.w * s; h = snap.h * s
        if (left) x = snap.x + snap.w - w
        if (top)  y = snap.y + snap.h - h
      }
      // Alt resizes symmetrically about the centre (both edges move).
      if (e.altKey) {
        const ccx = snap.x + snap.w / 2, ccy = snap.y + snap.h / 2
        if (left || right) { w = 2 * w - snap.w; x = ccx - w / 2 }
        if (top || bottom) { h = 2 * h - snap.h; y = ccy - h / 2 }
      }
      if (w < 4) { if (left) x = snap.x + snap.w - 4; w = 4 }
      if (h < 4) { if (top)  y = snap.y + snap.h - 4; h = 4 }
      // Rotation pivots on the box centre; resizing shifts that centre, which would
      // drag the whole (rotated) shape across the canvas. Compensate so the anchor
      // edge stays put on screen: offset by (I − R(θ))·(oldCentre − newCentre).
      if (rotDeg) {
        const dCx = (snap.x + snap.w / 2) - (x + w / 2)
        const dCy = (snap.y + snap.h / 2) - (y + h / 2)
        const a = (rotDeg * Math.PI) / 180, rc = Math.cos(a), rs = Math.sin(a)
        x += dCx - (rc * dCx - rs * dCy)
        y += dCy - (rs * dCx + rc * dCy)
      }
      setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
        if (el.id !== snap.id) return el
        if (snap.type === 'path') {
          const sw = snap.w || 1, sh = snap.h || 1
          const pts = (snap as PathElement).points.map(p => ({
            ...p,
            x: x + ((p.x - snap.x) / sw) * w,
            y: y + ((p.y - snap.y) / sh) * h,
            hIn:  p.hIn  ? [p.hIn[0]  / sw * w, p.hIn[1]  / sh * h] as [number, number] : p.hIn,
            hOut: p.hOut ? [p.hOut[0] / sw * w, p.hOut[1] / sh * h] as [number, number] : p.hOut,
          }))
          return { ...el, x, y, w, h, points: pts } as VectorElement
        }
        return { ...el, x, y, w, h } as VectorElement
      }) }))
      return
    }
  }, [])

  const onMouseUp = useCallback((e: React.MouseEvent) => {
    // Only the pointer that started the drag may end it (palm rejection).
    const upPid = (e as React.PointerEvent).pointerId
    if (dragRef.current && activePtrRef.current != null && upPid !== undefined && upPid !== activePtrRef.current) return
    activePtrRef.current = null
    // NOTE: the corner readout is NOT cleared here. onMouseUp is wired to pointerup /
    // pointercancel / pointerleave, and a background re-render can fire a spurious
    // `pointerleave` (with stale coords) that would wipe a still-valid readout. Instead
    // the hover handler clears it the moment the cursor moves off the corner, and
    // onMouseDown clears it when a gesture begins - which is all the UX needs.
    setMidPan(false)   // end of a middle-button pan → restore the tool cursor
    const pen = penRef.current
    if (pen?.dragging) setPenProgress({ ...pen, dragging: false })
    const drag = dragRef.current

    // Commit a freehand stroke: pencil → fitted open path, brush → filled ribbon.
    if (drag?.type === 'freehand') {
      const fh = freehandRef.current
      freehandRef.current = null
      dragRef.current = null
      const cs_ = csRef.current
      if (fh && fh.samples.length >= 2) {
        const opts = fhOptsRef.current
        const isBrush = toolRef.current === 'brush'
        let newEl: PathElement | null = null
        const base = {
          id: newId(), type: 'path' as const,
          rotation: 0, visible: true, locked: false, opacity: 100, zIndex: 0,
        }
        if (isBrush) {
          const widths = sampleWidths(fh.samples, opts.brushSize, opts.brushDynamics / 100, cs_.zoom)
          const ring = brushRibbon(fh.samples, widths)
          const points = ribbonToPathPoints(ring, 0.4 / cs_.zoom)
          if (points.length >= 3) {
            newEl = { ...base, name: t('apex_brush_name'), points, closed: true,
              fill: { type: 'solid', color: opts.color, opacity: 100 }, stroke: null,
              x: 0, y: 0, w: 0, h: 0 }
          }
        } else {
          const points = fitFreehandPath(fh.samples, 1.1 / cs_.zoom)
          if (points.length >= 2) {
            newEl = { ...base, name: t('apex_pencil_name'), points, closed: false,
              fill: { type: 'none' },
              stroke: { color: opts.color, opacity: 100, width: opts.pencilWidth, dashArray: [], cap: 'round', join: 'round' },
              x: 0, y: 0, w: 0, h: 0 }
          }
        }
        if (newEl) {
          const bb = pathBounds(newEl.points, newEl.closed)
          newEl.x = bb.x; newEl.y = bb.y
          newEl.w = bb.w || 1; newEl.h = bb.h || 1
          pushHistory()
          const el = newEl
          setPageData(prev => {
            const placed = { ...el, zIndex: prev.elements.length }
            // Live symmetry: drop the stroke into the drawing container.
            return placeInDrawSym({ ...prev, elements: [...prev.elements, placed] }, placed.id)
          })
          setSelectedIds([el.id])
        }
      }
      setFreehandTick(tk => tk + 1)
      return
    }

    // Commit a guide dragged out of a ruler (dropped back on the ruler = cancel).
    if (drag?.type === 'newguide') {
      dragRef.current = null
      setTempGuide(null)
      const canvas = canvasRef.current
      if (canvas) {
        const rect = canvas.getBoundingClientRect()
        const inRuler = e.clientX - rect.left <= RULER_PX || e.clientY - rect.top <= RULER_PX
        if (!inRuler) {
          const pt = toCanvas(e, rect, csRef.current)
          const g = { id: newId(), type: drag.guideType!, position: Math.round(drag.guideType === 'v' ? pt.x : pt.y) }
          pushHistory()
          setPageData(prev => ({ ...prev, guides: [...(prev.guides ?? []), g] }))
        }
      }
      return
    }
    // Dropping an existing guide on a ruler removes it.
    if (drag?.type === 'guide') {
      dragRef.current = null
      const canvas = canvasRef.current
      if (canvas) {
        const rect = canvas.getBoundingClientRect()
        const inRuler = e.clientX - rect.left <= RULER_PX || e.clientY - rect.top <= RULER_PX
        if (inRuler) {
          const gid = drag.guideId!
          setPageData(prev => ({ ...prev, guides: (prev.guides ?? []).filter(g => g.id !== gid) }))
        }
      }
      return
    }

    if (drag?.type === 'nodemarquee') {
      const m = marqueeRectRef.current
      if (m && (m.w > 2 || m.h > 2)) {
        const els = pageDataRef.current.elements
        const nodesIn = (p: PathElement): number[] => {
          const hits: number[] = []
          p.points.forEach((pt2, i) => {
            const w = localToWorld(pt2.x, pt2.y, p)
            if (w.x >= m.x && w.x <= m.x + m.w && w.y >= m.y && w.y <= m.y + m.h) hits.push(i)
          })
          return hits
        }
        const sel = selectedIdsRef.current
        let pe = sel.length === 1
          ? els.find(el => el.id === sel[0] && el.type === 'path') as PathElement | undefined
          : undefined
        // No path in node-edit yet: the marquee picks the topmost path with nodes
        // inside it (one path at a time, Illustrator-style direct selection).
        if (!pe) {
          const sorted = [...els].sort((a, b) => b.zIndex - a.zIndex)
          for (const el of sorted) {
            if (el.type !== 'path' || !el.visible || el.locked) continue
            if (nodesIn(el as PathElement).length) { pe = el as PathElement; setSelectedIds([el.id]); break }
          }
        }
        if (pe) {
          const hits = nodesIn(pe)
          // Shift extends the current node selection; a plain marquee replaces it.
          setNodeSel(prev => e.shiftKey ? Array.from(new Set([...prev, ...hits])) : hits)
        }
      }
    } else if (drag?.type === 'marquee') {
      const m = marqueeRectRef.current
      if (m && (m.w > 2 || m.h > 2)) {
        const inside = (b: { x:number;y:number;w:number;h:number }) =>
          b.x < m.x + m.w && b.x + b.w > m.x && b.y < m.y + m.h && b.y + b.h > m.y
        const els = pageDataRef.current.elements
        // Marquee selects the individual leaves it touches (clones excluded - they're
        // derived; select their container from the panel to move the pattern).
        const hits = els
          .filter(el => !isContainer(el) && !el.symOf && !effHidden(els, el) && !effLocked(els, el) && inside(elBBox(el)))
          .map(el => el.id)
        // Shift extends the selection; a plain marquee replaces it.
        setSelectedIds(prev => e.shiftKey ? Array.from(new Set([...prev, ...hits])) : Array.from(new Set(hits)))
      }
    } else if (drag && !drag.moved && (drag.type === 'create')) {
      // A click with the shape tool created a zero-size element → drop it.
      const nid = drag.newEl?.id
      if (nid) setPageData(prev => ({ ...prev, elements: prev.elements.filter(e2 => e2.id !== nid) }))
    } else if (drag?.type === 'create' && drag.moved && drag.newEl) {
      // Shape committed → drop it into the drawing symmetry container.
      const nid = drag.newEl.id
      if (symRef.current.mode !== 'off') setPageData(prev => placeInDrawSym(prev, nid))
    } else if (drag?.type === 'move' && drag.dupIds && !drag.moved) {
      // Alt-click without an actual drag: discard the speculative duplicates.
      const dup = new Set(drag.dupIds)
      setPageData(prev => ({ ...prev, elements: prev.elements.filter(e2 => !dup.has(e2.id)) }))
      if (drag.origIds) setSelectedIds(drag.origIds)
      past.current.pop()   // drop the now-pointless history entry
    }
    setMarquee(null); marqueeRef.current = null; marqueeRectRef.current = null
    setGuides({ vx: [], hy: [] })
    snapTouchRef.current = null; setSnapTouch(null)
    dragRef.current = null
  }, [t, pushHistory, placeInDrawSym])
  return {
    onMouseDown, onMouseMove, onMouseUp,
  }
}
