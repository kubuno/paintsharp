import type { TFunction } from 'i18next'
import type { RefObject, Dispatch, SetStateAction } from 'react'
import { uid } from '../../shared/uid'
import { type Annotation } from '../../api'
import { type PlacedSignature } from '../PdfSignatureDialog'
import { Tool } from './constants'

export interface UseCanvasInteractionsProps {
  drawCanvasRef: RefObject<HTMLCanvasElement | null>
  freehandRef: RefObject<[number, number][]>
  scale: number
  selectedColor: string
  pageW: number
  pageH: number
  annotationsRef: RefObject<Annotation[]>
  bboxOf: (a: Annotation) => { x: number; y: number; w: number; h: number; }
  shiftRef: RefObject<boolean>
  coordsFromEvent: (e: React.MouseEvent) => { x: number; y: number; }
  activeTool: Tool
  pendingSigRef: RefObject<PlacedSignature | null>
  addAnnotation: (ann: Annotation) => void
  currentPage: number
  pxToPoint: (px: number) => number
  setActiveTool: Dispatch<SetStateAction<Tool>>
  annotations: Annotation[]
  hitTestR: (a: Annotation, pt: { x: number; y: number; }) => boolean
  toggleSel: (id: string) => void
  selectedIds: string[]
  selectOnly: (id: string | null) => void
  dragOrigRef: RefObject<Map<string, { x: number; y: number; points?: [number, number][]; }>>
  elDragRef: RefObject<{ id: string; mode: "move" | "resize" | "rotate"; handle?: string; startX: number; startY: number; orig: { x: number; y: number; width: number; height: number; }; origRot?: number; center?: { x: number; y: number; }; startAngle?: number; group?: { id: string; x: number; y: number; }[]; moved?: boolean; } | null>
  clearSel: () => void
  marqueeStartRef: RefObject<{ x: number; y: number; } | null>
  setDrawing: Dispatch<SetStateAction<boolean>>
  setShapeStart: Dispatch<SetStateAction<{ x: number; y: number; } | null>>
  fontSize: number
  t: TFunction<"paintsharp", undefined>
  fontFamily: string
  snapshot: () => void
  setEditingTextId: Dispatch<SetStateAction<string | null>>
  activeStamp: string
  customStampText: string
  customStampColor: string
  dragSnappedRef: RefObject<boolean>
  updateAnn: (aid: string, patch: Record<string, unknown>) => void
  rotationOf: (a: Annotation) => number
  setGuides: Dispatch<SetStateAction<{ v: number[]; h: number[]; }>>
  setAnnotations: Dispatch<SetStateAction<Annotation[]>>
  setDirty: Dispatch<SetStateAction<boolean>>
  setMarquee: Dispatch<SetStateAction<{ x: number; y: number; w: number; h: number; } | null>>
  drawing: boolean
  shapeStart: { x: number; y: number; } | null
  setShapeDraft: Dispatch<SetStateAction<{ x: number; y: number; w: number; h: number; } | null>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  shapeDraft: { x: number; y: number; w: number; h: number; } | null
}

export function useCanvasInteractions(p: UseCanvasInteractionsProps) {
  const { drawCanvasRef, freehandRef, scale, selectedColor, pageW, pageH, annotationsRef, bboxOf, shiftRef, coordsFromEvent, activeTool, pendingSigRef, addAnnotation, currentPage, pxToPoint, setActiveTool, annotations, hitTestR, toggleSel, selectedIds, selectOnly, dragOrigRef, elDragRef, clearSel, marqueeStartRef, setDrawing, setShapeStart, fontSize, t, fontFamily, snapshot, setEditingTextId, activeStamp, customStampText, customStampColor, dragSnappedRef, updateAnn, rotationOf, setGuides, setAnnotations, setDirty, setMarquee, drawing, shapeStart, setShapeDraft, setSelectedIds, shapeDraft } = p
const SNAP_PX = 6

  // Draws the ink in progress, smoothed with quadratic curves (segment midpoints),
  // on the oversampled (DPR) drawing layer → crisp, fluid rendering.
  const drawInk = () => {
    const dc = drawCanvasRef.current; if (!dc) return
    const ctx = dc.getContext('2d'); if (!ctx) return
    ctx.save(); ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, dc.width, dc.height); ctx.restore()
    const pts = freehandRef.current
    if (pts.length < 2) return
    ctx.beginPath()
    ctx.moveTo(pts[0][0] * scale, pts[0][1] * scale)
    for (let i = 1; i < pts.length - 1; i++) {
      const cx = pts[i][0] * scale, cy = pts[i][1] * scale
      const mx = ((pts[i][0] + pts[i + 1][0]) / 2) * scale, my = ((pts[i][1] + pts[i + 1][1]) / 2) * scale
      ctx.quadraticCurveTo(cx, cy, mx, my)
    }
    const last = pts[pts.length - 1]
    ctx.lineTo(last[0] * scale, last[1] * scale)
    ctx.strokeStyle = selectedColor
    ctx.lineWidth = 2 * scale
    ctx.lineCap = 'round'; ctx.lineJoin = 'round'
    ctx.stroke()
  }

  // Snapping: aligns the dragged box (in points) with the edges/centres of the
  // other elements and of the page. Returns the offset to apply + the guides.
  const computeSnap = (box: { x: number; y: number; w: number; h: number }, excl: Set<string>) => {
    const thr = SNAP_PX / scale
    const vT: number[] = [0, pageW / 2, pageW]
    const hT: number[] = [0, pageH / 2, pageH]
    annotationsRef.current.forEach(a => {
      if (excl.has(a.id)) return
      const b = bboxOf(a)
      vT.push(b.x, b.x + b.w / 2, b.x + b.w)
      hT.push(b.y, b.y + b.h / 2, b.y + b.h)
    })
    const boxV = [box.x, box.x + box.w / 2, box.x + box.w]
    const boxH = [box.y, box.y + box.h / 2, box.y + box.h]
    let dx = 0, dy = 0, gv: number | null = null, gh: number | null = null, bestX = thr + 1, bestY = thr + 1
    for (const t of vT) for (const v of boxV) { const d = t - v; if (Math.abs(d) < Math.abs(bestX)) { bestX = d; gv = t } }
    for (const t of hT) for (const v of boxH) { const d = t - v; if (Math.abs(d) < Math.abs(bestY)) { bestY = d; gh = t } }
    if (Math.abs(bestX) <= thr) dx = bestX; else gv = null
    if (Math.abs(bestY) <= thr) dy = bestY; else gh = null
    return { dx, dy, guides: { v: gv != null ? [gv] : [], h: gh != null ? [gh] : [] } }
  }

  const handleCanvasMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return  // left click only (middle click → pan via the container)
    shiftRef.current = e.shiftKey
    const { x, y } = coordsFromEvent(e)

    // Pending signature: the click places it, centred under the cursor.
    if (activeTool === 'signature' && pendingSigRef.current) {
      const sig = pendingSigRef.current
      pendingSigRef.current = null
      const w = Math.min(200, pageW * 0.4)
      const h = Math.max(20, w * (sig.ratio || 0.35))
      addAnnotation({
        id: uid(), type: 'signature', page: currentPage,
        x: pxToPoint(x) - w / 2, y: pxToPoint(y) - h / 2, width: w, height: h,
        signatureData: sig.data, color: sig.color,
        createdAt: new Date().toISOString(),
      } as Annotation)
      setActiveTool('select')
      return
    }

    // Select tool: grab the topmost element under the cursor (move,
    // possibly grouped). Shift-click = add/remove from the selection. Click in
    // empty space = rubber-band selection rectangle.
    if (activeTool === 'select') {
      const pt = { x: pxToPoint(x), y: pxToPoint(y) }
      const hit = [...annotations].reverse().find(a => hitTestR(a, pt))
      if (hit) {
        if (e.shiftKey) { toggleSel(hit.id); return }
        // Keep a multi-selection when grabbing an already selected element.
        const ids = selectedIds.includes(hit.id) && selectedIds.length > 1 ? selectedIds : [hit.id]
        if (!(selectedIds.includes(hit.id) && selectedIds.length > 1)) selectOnly(hit.id)
        const a = hit as unknown as { x: number; y: number; width?: number; height?: number }
        dragOrigRef.current = new Map()
        ids.forEach(eid => {
          const el = annotationsRef.current.find(z => z.id === eid) as unknown as { x: number; y: number; points?: [number, number][] } | undefined
          if (el) dragOrigRef.current.set(eid, { x: el.x, y: el.y, points: el.points ? el.points.map(p => [...p] as [number, number]) : undefined })
        })
        elDragRef.current = { id: hit.id, mode: 'move', startX: x, startY: y, orig: { x: a.x, y: a.y, width: a.width ?? 0, height: a.height ?? 0 } }
      } else {
        if (!e.shiftKey) clearSel()
        marqueeStartRef.current = { x, y }
      }
      return
    }

    if (activeTool === 'freehand') {
      setDrawing(true)
      freehandRef.current = [[pxToPoint(x), pxToPoint(y)]]
      return
    }

    if (['rect', 'ellipse', 'line', 'arrow', 'highlight', 'underline', 'strikethrough'].includes(activeTool)) {
      setShapeStart({ x: pxToPoint(x), y: pxToPoint(y) })
      return
    }

    const ptX = pxToPoint(x)
    const ptY = pxToPoint(y)
    const newId = uid()

    if (activeTool === 'text') {
      const tid = uid()
      addAnnotation({
        id: tid, type: 'text', page: currentPage,
        x: ptX, y: ptY, width: 220, height: Math.max(40, fontSize * 1.6),
        content: t('pdf_default_text'), fontSize, fontFamily,
        color: selectedColor === '#ffff00' ? '#000000' : selectedColor,
        bold: false, italic: false, align: 'left',
        createdAt: new Date().toISOString(),
      })
      setActiveTool('select')
      // Directly opens in-place editing (implicit double-click, Acrobat-style).
      snapshot()
      setEditingTextId(tid)
      return
    }

    if (activeTool === 'sticky-note') {
      addAnnotation({
        id: newId, type: 'sticky-note', page: currentPage,
        x: ptX, y: ptY,
        content: '', color: '#ffff88', isOpen: true,
        createdAt: new Date().toISOString(),
      })
      setActiveTool('select')
      return
    }

    if (activeTool === 'stamp') {
      addAnnotation({
        id: newId, type: 'stamp', page: currentPage,
        x: ptX - 80, y: ptY - 20,
        stampType: activeStamp as never,
        ...(activeStamp === 'custom' ? { customLabel: customStampText || 'STAMP', color: customStampColor } : {}),
        width: 160, height: 40, opacity: 1,
        createdAt: new Date().toISOString(),
      } as Annotation)
      setActiveTool('select')
      return
    }

    if (activeTool === 'form-text') {
      addAnnotation({
        id: newId, type: 'form-text', page: currentPage,
        x: ptX, y: ptY, width: 180, height: 28,
        fieldName: `field_${Date.now()}`, value: '',
        required: false, label: t('pdf_form_text_label'),
        createdAt: new Date().toISOString(),
      })
      setActiveTool('select')
      return
    }

    if (activeTool === 'form-checkbox') {
      addAnnotation({
        id: newId, type: 'form-checkbox', page: currentPage,
        x: ptX, y: ptY, width: 16, height: 16,
        fieldName: `check_${Date.now()}`, value: false,
        required: false,
        createdAt: new Date().toISOString(),
      })
      setActiveTool('select')
      return
    }
  }

  const handleCanvasMouseMove = (e: React.MouseEvent) => {
    const { x, y } = coordsFromEvent(e)
    const ptX = pxToPoint(x), ptY = pxToPoint(y)

    // Move (possibly grouped) / resize / rotation in progress.
    if (elDragRef.current) {
      if (!dragSnappedRef.current) { snapshot(); dragSnappedRef.current = true } // historique
      const { mode, handle, startX, startY, orig } = elDragRef.current
      let dx = pxToPoint(x - startX), dy = pxToPoint(y - startY)
      if (mode === 'rotate') {
        const d = elDragRef.current
        const c = d.center!
        const ang = Math.atan2(ptY - c.y, ptX - c.x)
        let deg = (d.origRot ?? 0) + ((ang - (d.startAngle ?? 0)) * 180) / Math.PI
        // Maj = crans de 15° ; petit aimant autour de 0/90/180/270.
        if (shiftRef.current) deg = Math.round(deg / 15) * 15
        deg = ((deg % 360) + 360) % 360
        for (const snap of [0, 90, 180, 270, 360]) if (Math.abs(deg - snap) < 3) deg = snap % 360
        updateAnn(d.id, { rotation: deg === 0 ? undefined : Math.round(deg * 10) / 10 })
        elDragRef.current.moved = true
        return
      }
      if (mode === 'resize') {
        // A rotated object is resized in ITS frame: project the cursor
        // delta onto the element's local axes.
        const el = annotationsRef.current.find(a => a.id === elDragRef.current!.id)
        const rot = el ? rotationOf(el) : 0
        if (rot) {
          const rad = (-rot * Math.PI) / 180
          const ldx = dx * Math.cos(rad) - dy * Math.sin(rad)
          const ldy = dx * Math.sin(rad) + dy * Math.cos(rad)
          dx = ldx; dy = ldy
        }
      }
      if (mode === 'move') {
        // Shift = constrain to the dominant axis only (straight move).
        if (shiftRef.current) { if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0 }
        // Snapping on the primary element's box (unless Shift).
        let gv: number[] = [], gh: number[] = []
        if (!shiftRef.current) {
          const base = bboxOf(annotationsRef.current.find(a => a.id === elDragRef.current!.id)!)
          // base reflects the CURRENT position; restart from the primary's origin.
          const o = dragOrigRef.current.get(elDragRef.current!.id)
          const ox = o?.x ?? base.x, oy = o?.y ?? base.y
          const snap = computeSnap({ x: ox + dx, y: oy + dy, w: base.w, h: base.h }, new Set(dragOrigRef.current.keys()))
          dx += snap.dx; dy += snap.dy; gv = snap.guides.v; gh = snap.guides.h
        }
        setGuides({ v: gv, h: gh })
        const fdx = dx, fdy = dy
        setAnnotations(prev => prev.map(a => {
          const o = dragOrigRef.current.get(a.id)
          if (!o) return a
          if (o.points) return { ...a, points: o.points.map(p => [p[0] + fdx, p[1] + fdy] as [number, number]) } as Annotation
          return { ...a, x: o.x + fdx, y: o.y + fdy } as Annotation
        }))
        setDirty(true)
      } else {
        const h = handle ?? ''
        let nx = orig.x, ny = orig.y, nw = orig.width, nh = orig.height
        if (h.includes('e')) nw = Math.max(8, orig.width + dx)
        if (h.includes('s')) nh = Math.max(8, orig.height + dy)
        if (h.includes('w')) { nx = orig.x + dx; nw = Math.max(8, orig.width - dx) }
        if (h.includes('n')) { ny = orig.y + dy; nh = Math.max(8, orig.height - dy) }
        // Shift on a corner handle = keep the original ratio.
        if (shiftRef.current && h.length === 2 && orig.width > 0 && orig.height > 0) {
          const ar = orig.width / orig.height
          if (nw / nh > ar) nw = nh * ar; else nh = nw / ar
          if (h.includes('w')) nx = orig.x + (orig.width - nw)
          if (h.includes('n')) ny = orig.y + (orig.height - nh)
        }
        updateAnn(elDragRef.current.id, { x: nx, y: ny, width: nw, height: nh })
      }
      elDragRef.current.moved = true
      return
    }

    // Rubber-band selection rectangle.
    if (marqueeStartRef.current) {
      const s = marqueeStartRef.current
      setMarquee({ x: Math.min(s.x, x), y: Math.min(s.y, y), w: Math.abs(x - s.x), h: Math.abs(y - s.y) })
      return
    }

    if (drawing && activeTool === 'freehand') {
      freehandRef.current.push([ptX, ptY])
      drawInk()
      return
    }

    if (shapeStart && ['rect', 'ellipse', 'line', 'arrow', 'highlight', 'underline', 'strikethrough'].includes(activeTool)) {
      if (activeTool === 'line' || activeTool === 'arrow') {
        let ex = ptX, ey = ptY
        if (shiftRef.current) {
          // Snap the angle to a multiple of 45°.
          const ang = Math.atan2(ey - shapeStart.y, ex - shapeStart.x)
          const snapped = Math.round(ang / (Math.PI / 4)) * (Math.PI / 4)
          const len = Math.hypot(ex - shapeStart.x, ey - shapeStart.y)
          ex = shapeStart.x + Math.cos(snapped) * len
          ey = shapeStart.y + Math.sin(snapped) * len
        }
        setShapeDraft({ x: shapeStart.x, y: shapeStart.y, w: ex - shapeStart.x, h: ey - shapeStart.y })
      } else {
        let w = ptX - shapeStart.x, h = ptY - shapeStart.y
        // Shift = perfect square / circle for rect & ellipse.
        if (shiftRef.current && (activeTool === 'rect' || activeTool === 'ellipse')) {
          const s = Math.max(Math.abs(w), Math.abs(h))
          w = Math.sign(w || 1) * s; h = Math.sign(h || 1) * s
        }
        setShapeDraft({ x: Math.min(shapeStart.x, shapeStart.x + w), y: Math.min(shapeStart.y, shapeStart.y + h), w: Math.abs(w), h: Math.abs(h) })
      }
    }
  }

  const handleCanvasMouseUp = (e: React.MouseEvent) => {
    if (elDragRef.current) {
      // Drag without movement = plain click: no snapshot was taken (it is
      // only captured on the first mousemove), so nothing to clean up here.
      elDragRef.current = null; dragSnappedRef.current = false; dragOrigRef.current = new Map()
      setGuides({ v: [], h: [] })
      return
    }

    // End of the rubber band → select the intersected elements.
    // (The box is recomputed from the start point + the release position
    //  rather than reading the `marquee` state, which may be stale without a re-render.)
    if (marqueeStartRef.current) {
      const s = marqueeStartRef.current
      const up = coordsFromEvent(e)
      const m = { x: Math.min(s.x, up.x), y: Math.min(s.y, up.y), w: Math.abs(up.x - s.x), h: Math.abs(up.y - s.y) }
      marqueeStartRef.current = null
      setMarquee(null)
      if (m.w > 3 || m.h > 3) {
        const r = { x: pxToPoint(m.x), y: pxToPoint(m.y), w: pxToPoint(m.w), h: pxToPoint(m.h) }
        const ids = annotationsRef.current.filter(a => {
          const b = bboxOf(a)
          return b.x < r.x + r.w && b.x + b.w > r.x && b.y < r.y + r.h && b.y + b.h > r.y
        }).map(a => a.id)
        setSelectedIds(prev => e.shiftKey ? [...new Set([...prev, ...ids])] : ids)
      }
      return
    }

    const { x, y } = coordsFromEvent(e)
    const ptX = pxToPoint(x), ptY = pxToPoint(y)
    const newId = uid()

    if (drawing && activeTool === 'freehand') {
      setDrawing(false)
      const pts = [...freehandRef.current, [ptX, ptY]] as [number, number][]
      if (pts.length > 2) {
        addAnnotation({
          id: newId, type: 'freehand', page: currentPage,
          x: 0, y: 0,
          points: pts,
          color: selectedColor, strokeWidth: 2, opacity: 1,
          createdAt: new Date().toISOString(),
        })
      }
      freehandRef.current = []
      // Clear the drawing canvas (the ink becomes an SVG annotation).
      const dc = drawCanvasRef.current
      if (dc) { const c = dc.getContext('2d'); if (c) { c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.clearRect(0, 0, dc.width, dc.height); c.restore() } }
      return
    }

    if (shapeStart && shapeDraft && (Math.abs(shapeDraft.w) > 3 || Math.abs(shapeDraft.h) > 3)) {
      const { x: sx, y: sy, w, h } = shapeDraft

      if (['highlight', 'underline', 'strikethrough'].includes(activeTool)) {
        addAnnotation({
          id: newId, type: activeTool as 'highlight' | 'underline' | 'strikethrough',
          page: currentPage, x: sx, y: sy, width: w, height: h,
          color: selectedColor, opacity: 0.4,
          createdAt: new Date().toISOString(),
        })
      } else {
        addAnnotation({
          id: newId, type: activeTool as 'rect' | 'ellipse' | 'line' | 'arrow',
          page: currentPage, x: sx, y: sy, width: w, height: h,
          strokeColor: selectedColor, strokeWidth: 2,
          fillColor: undefined, fillOpacity: 0.1, opacity: 1,
          createdAt: new Date().toISOString(),
        })
      }
      setActiveTool('select')
    }

    setShapeStart(null)
    setShapeDraft(null)
  }

  return { handleCanvasMouseDown, handleCanvasMouseMove, handleCanvasMouseUp }
}
