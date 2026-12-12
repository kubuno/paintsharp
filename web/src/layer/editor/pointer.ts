import { Crop, Pencil } from 'lucide-react'
import { getTool } from '../tools/handlers'
import { findInTree } from '../model/tree'
import { pointInQuad } from './helpers'
import type { EditorState, EditorApi } from './context'

export function makePointer(S: EditorState, F: EditorApi) {
  const { activePtrId, activeRef, canvasRef, cropDrag, cropRectRef, docSize, dragPan, dragRot, editingMask, fgRef, fontFamily, fontSize, gesture, isDrawing, lassoPts, layersRef, maskStroke, penEverRef, penTiltRef, rotRef, selModeRef, selStart, selection, setCropRect, setSelection, setTextEdit, setTextValue, setViewRot, setViewState, spaceHeld, textEdit, textValue, toolGesture, toolIdRef, toolRef, touchPts, velPrev, viewSizeRef, vsRef, xf, xfActive, xfDrag, zoomDrag } = S

  // ── Two-finger gestures (pinch-zoom · rotate · pan) ──────────────────────────
  function beginGesture() {
    F.abortBrushStroke()            // a finger may have started drawing first
    activePtrId.current = null
    const pts = [...touchPts.current.values()]
    if (pts.length < 2) return
    const rect = canvasRef.current?.getBoundingClientRect()
    if (!rect) return
    const ax = pts[0].x - rect.left, ay = pts[0].y - rect.top
    const bx = pts[1].x - rect.left, by = pts[1].y - rect.top
    const midX = (ax + bx) / 2, midY = (ay + by) / 2
    const vs = vsRef.current
    const [bmx, bmy] = F.screenToBase(midX, midY)
    gesture.current = {
      startDist:  Math.max(1, Math.hypot(bx - ax, by - ay)),
      startAngle: Math.atan2(by - ay, bx - ax),
      startZoom:  vs.zoom,
      startRot:   rotRef.current,
      docMidX:    (bmx - vs.panX) / vs.zoom,
      docMidY:    (bmy - vs.panY) / vs.zoom,
    }
  }


  function updateGesture() {
    const g = gesture.current
    const pts = [...touchPts.current.values()]
    if (!g || pts.length < 2) return
    const rect = canvasRef.current?.getBoundingClientRect()
    if (!rect) return
    const ax = pts[0].x - rect.left, ay = pts[0].y - rect.top
    const bx = pts[1].x - rect.left, by = pts[1].y - rect.top
    const dist = Math.max(1, Math.hypot(bx - ax, by - ay))
    const ang  = Math.atan2(by - ay, bx - ax)
    const midX = (ax + bx) / 2, midY = (ay + by) / 2

    const nz = Math.min(20, Math.max(0.02, g.startZoom * (dist / g.startDist)))
    const nr = g.startRot + (ang - g.startAngle)
    // Re-pan so the doc point under the fingers' midpoint stays anchored. Combined
    // with the centre rotation this reads as zoom+rotate about the midpoint.
    const [bmx, bmy] = F.rotAround(midX, midY, -nr)
    const panX = bmx - nz * g.docMidX
    const panY = bmy - nz * g.docMidY
    rotRef.current = nr
    setViewRot(nr)
    setViewState({ zoom: nz, panX, panY })
  }


  // ── Pointer handlers (mouse · finger/touch · pen/Apple Pencil) ───────────
  // Rasterise the in-progress text box onto the active raster layer (alpha over),
  // then close the editor. Called on commit (Ctrl/⌘+Enter, blur, or tool switch).
  function commitText() {
    const te = textEdit
    const val = textValue
    setTextEdit(null); setTextValue('')
    if (!te || !val.trim()) return
    const id = activeRef.current
    const layer = id ? findInTree(layersRef.current, id) : null
    if (!id || !layer || layer.locked || layer.children) return
    const { w, h } = docSize.current
    const c = document.createElement('canvas'); c.width = w; c.height = h
    const ctx = c.getContext('2d'); if (!ctx) return
    const fs = fontSize
    ctx.fillStyle = fgRef.current
    ctx.textBaseline = 'top'
    ctx.font = `${fs}px ${fontFamily}, sans-serif`
    const lh = fs * 1.25
    // The contentEditable box adds half-leading above the first glyph; mirror it
    // so the rasterised text lands where the user saw it.
    const pad = (lh - fs) / 2
    val.split('\n').forEach((line, i) => ctx.fillText(line, te.dx, te.dy + pad + i * lh))
    const textPx = new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer)

    F.pushUndo(id)
    const base = F.readTex(id)
    if (base) {
      for (let i = 0; i < base.length; i += 4) {
        const ta = textPx[i + 3] / 255
        if (ta <= 0) continue
        const dA = base[i + 3] / 255
        const outA = ta + dA * (1 - ta)
        if (outA < 0.0001) { base[i + 3] = 0; continue }
        base[i]     = Math.round((textPx[i]     * ta + base[i]     * dA * (1 - ta)) / outA)
        base[i + 1] = Math.round((textPx[i + 1] * ta + base[i + 1] * dA * (1 - ta)) / outA)
        base[i + 2] = Math.round((textPx[i + 2] * ta + base[i + 2] * dA * (1 - ta)) / outA)
        base[i + 3] = Math.round(outA * 255)
      }
      F.writeTex(id, base)
    }
  }


  function onPointerDown(e: React.PointerEvent) {
    // Track every touch contact; a second finger turns the interaction into a
    // pinch-zoom / rotate / pan gesture (and aborts any single-finger stroke).
    if (e.pointerType === 'touch') {
      touchPts.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
      if (touchPts.current.size >= 2) { e.preventDefault(); beginGesture(); return }
    }

    // Zoom tool - handled before the left-button-only guard so right click works.
    // Click: left = in, right = out. Drag: up/right = in, down/left = out (scrubby).
    if (toolRef.current === 'zoom' && (e.button === 0 || e.button === 2)) {
      e.preventDefault()
      ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
      const rect0 = canvasRef.current?.getBoundingClientRect()
      const zx = e.clientX - (rect0?.left ?? 0), zy = e.clientY - (rect0?.top ?? 0)
      zoomDrag.current = { x0:zx, y0:zy, startZoom:vsRef.current.zoom, button:e.button, moved:false }
      return
    }

    if (e.button !== 0) return
    // Only one pointer draws at a time - a second finger/palm landing mid-stroke
    // must not hijack the active pointer.
    if (activePtrId.current !== null) return

    if (e.pointerType === 'pen') penEverRef.current = true
    // Palm rejection: once a stylus has been used, ignore touch contacts (palm)
    // for drawing so the Apple Pencil stays in control.
    if (e.pointerType === 'touch' && penEverRef.current) return

    e.preventDefault()
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    activePtrId.current = e.pointerId
    const rect = canvasRef.current?.getBoundingClientRect()
    if (!rect) return
    const cx = e.clientX - rect.left, cy = e.clientY - rect.top

    // A registered handler takes precedence over the legacy if-chain, which is
    // what lets new tools ship without touching this function.
    const handler = getTool(toolIdRef.current)
    if (handler?.onDown && !spaceHeld.current) {
      toolGesture.current = true
      handler.onDown(F.makeToolCtx(), F.toolPointer(e, cx, cy))
      return
    }

    const t = toolRef.current
    // Space held → temporary hand: pan regardless of the active tool.
    if (t === 'hand' || spaceHeld.current) {
      dragPan.current = { sx: e.clientX, sy: e.clientY, px: vsRef.current.panX, py: vsRef.current.panY }
      return
    }
    if (t === 'crop') {
      const [dx, dy] = F.screenToDoc(cx, cy)
      const r = cropRectRef.current
      if (r) {
        // Grab a corner handle (≤ 12 screen px) → resize; inside → move; else new.
        const corners: [number, number, 'nw'|'ne'|'se'|'sw'][] = [
          [r.x, r.y, 'nw'], [r.x + r.w, r.y, 'ne'], [r.x + r.w, r.y + r.h, 'se'], [r.x, r.y + r.h, 'sw'],
        ]
        for (const [hx, hy, mode] of corners) {
          const [sx2, sy2] = F.docToScreen(hx, hy)
          if (Math.hypot(sx2 - cx, sy2 - cy) <= 12) {
            cropDrag.current = { mode, sx: dx, sy: dy, start: { ...r } }
            return
          }
        }
        if (dx >= r.x && dx <= r.x + r.w && dy >= r.y && dy <= r.y + r.h) {
          cropDrag.current = { mode: 'move', sx: dx, sy: dy, start: { ...r } }
          return
        }
      }
      cropDrag.current = { mode: 'new', sx: dx, sy: dy, start: { x: dx, y: dy, w: 0, h: 0 } }
      setCropRect({ x: dx, y: dy, w: 0, h: 0 })
      return
    }
    if (t === 'rotate') {
      const { w, h } = viewSizeRef.current
      const startAngle = Math.atan2(cy - h / 2, cx - w / 2)
      dragRot.current = { startAngle, startRot: rotRef.current }
      return
    }
    if (t === 'text') {
      // Commit any open text box, then open a fresh one at the clicked doc point.
      ;(e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId)
      activePtrId.current = null
      commitText()
      const [dx, dy] = F.screenToDoc(cx, cy)
      setTextEdit({ dx, dy }); setTextValue('')
      return
    }
    if (t === 'eyedrop') { F.pickColor(cx, cy); return }
    if (t === 'fill')    { F.pushUndo(); F.floodFill(cx, cy); return }
    if (t === 'magic')   { selModeRef.current = F.selModeFromEvent(e); F.magicSelect(cx, cy); return }
    if (t === 'transform') {
      if (!xfActive.current) F.enterTransform()
      const [dxp,dyp] = F.screenToDoc(cx, cy)
      const cs = F.xfCornersScreen()
      let near = -1, nd = 14
      cs.forEach((p,i)=>{ const d=Math.hypot(p[0]-cx,p[1]-cy); if(d<nd){nd=d;near=i} })
      const { w, h } = docSize.current, pvx=w/2, pvy=h/2
      const mode: 'move'|'scale'|'rotate' = near>=0 ? 'scale' : (pointInQuad(cx,cy,cs) ? 'move' : 'rotate')
      xfDrag.current = { mode, downX:dxp, downY:dyp, start:{...xf.current},
                         startDist:Math.hypot(dxp-pvx,dyp-pvy)||1, startAng:Math.atan2(dyp-pvy,dxp-pvx) }
      return
    }
    if (t === 'lasso') {
      selModeRef.current = F.selModeFromEvent(e)
      const [dx, dy] = F.screenToDoc(cx, cy)
      lassoPts.current = [{ x: dx, y: dy }]
      return
    }
    if (t === 'rect-sel' || t === 'ellipse-sel') {
      selModeRef.current = F.selModeFromEvent(e)
      const [dx, dy] = F.screenToDoc(cx, cy)
      selStart.current = { x: dx, y: dy }
      setSelection({ x: dx, y: dy, w: 0, h: 0 })
      return
    }
    if (t === 'brush' || t === 'eraser') {
      // Alt+click = temporary eyedropper (sample without leaving the brush).
      if (e.altKey) { F.pickColor(cx, cy, true); return }
      const al = findInTree(layersRef.current, activeRef.current!)
      if (editingMask && al?.mask?.enabled) {
        isDrawing.current = true
        F.initMaskStroke(cx, cy, t === 'eraser', F.getEffectivePressure(e)) // undo pushed on merge
      } else {
        // Undo history is pushed at merge time (dirty-rect snapshot of the stroke).
        isDrawing.current = true
        F.initBrushStroke(cx, cy, t === 'eraser', F.getEffectivePressure(e))
      }
    }
  }


  function onPointerMove(e: React.PointerEvent) {
    const rect = canvasRef.current?.getBoundingClientRect()
    if (!rect) return
    const cx = e.clientX - rect.left, cy = e.clientY - rect.top

    // Registered handlers get both hover and drag; the cursor overlay still
    // follows so the user keeps their crosshair.
    const mvHandler = getTool(toolIdRef.current)
    if (mvHandler?.onMove && !spaceHeld.current && !gesture.current) {
      mvHandler.onMove(F.makeToolCtx(), F.toolPointer(e, cx, cy))
      F.drawCursor(cx, cy)
      if (toolGesture.current) return
      return
    }

    // Two-finger gesture takes priority over everything else.
    if (e.pointerType === 'touch' && touchPts.current.has(e.pointerId)) {
      touchPts.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
      if (gesture.current && touchPts.current.size >= 2) { e.preventDefault(); updateGesture(); return }
    }

    F.drawCursor(cx, cy)

    // Rotate tool: angle dragged about the viewport centre, Shift snaps to 15°.
    if (dragRot.current) {
      const { w, h } = viewSizeRef.current
      const ang = Math.atan2(cy - h / 2, cx - w / 2)
      let rot = dragRot.current.startRot + (ang - dragRot.current.startAngle)
      if (e.shiftKey) { const step = Math.PI / 12; rot = Math.round(rot / step) * step }
      // Normalise to (-π, π]
      rot = ((rot + Math.PI) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI) - Math.PI
      rotRef.current = rot
      setViewRot(rot)
      return
    }

    // Zoom tool scrubby drag: right/up → zoom in, left/down → zoom out
    if (zoomDrag.current) {
      const z = zoomDrag.current
      const delta = (cx - z.x0) + (z.y0 - cy)
      if (Math.abs(delta) > 4) z.moved = true
      F.setZoomAt(z.x0, z.y0, z.startZoom * Math.exp(delta * 0.01))
      return
    }

    // Pan is handled by global window listener
    if (dragPan.current) return

    // Crop tool drag: create / move / resize the pending crop rectangle.
    if (cropDrag.current && toolRef.current === 'crop') {
      const [dx, dy] = F.screenToDoc(cx, cy)
      const d = cropDrag.current
      const { w: dw, h: dh } = docSize.current
      const clampX = (v: number) => Math.max(0, Math.min(dw, v))
      const clampY = (v: number) => Math.max(0, Math.min(dh, v))
      if (d.mode === 'new') {
        const x0 = clampX(Math.min(d.sx, dx)), y0 = clampY(Math.min(d.sy, dy))
        const x1 = clampX(Math.max(d.sx, dx)), y1 = clampY(Math.max(d.sy, dy))
        setCropRect({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
      } else if (d.mode === 'move') {
        const nx = Math.max(0, Math.min(dw - d.start.w, d.start.x + (dx - d.sx)))
        const ny = Math.max(0, Math.min(dh - d.start.h, d.start.y + (dy - d.sy)))
        setCropRect({ ...d.start, x: nx, y: ny })
      } else {
        // Corner resize: the opposite corner stays anchored.
        const ax = d.mode === 'nw' || d.mode === 'sw' ? d.start.x + d.start.w : d.start.x
        const ay = d.mode === 'nw' || d.mode === 'ne' ? d.start.y + d.start.h : d.start.y
        const x0 = clampX(Math.min(ax, dx)), y0 = clampY(Math.min(ay, dy))
        const x1 = clampX(Math.max(ax, dx)), y1 = clampY(Math.max(ay, dy))
        setCropRect({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
      }
      return
    }

    if (xfDrag.current && toolRef.current === 'transform') {
      const [dxp,dyp] = F.screenToDoc(cx, cy)
      const d = xfDrag.current, { w, h } = docSize.current, pvx=w/2, pvy=h/2
      if (d.mode==='move')       xf.current = { ...d.start, tx:d.start.tx+(dxp-d.downX), ty:d.start.ty+(dyp-d.downY) }
      else if (d.mode==='scale') xf.current = { ...d.start, scale:Math.max(0.05, d.start.scale*(Math.hypot(dxp-pvx,dyp-pvy)/d.startDist)) }
      else                       xf.current = { ...d.start, rot:d.start.rot + (Math.atan2(dyp-pvy,dxp-pvx)-d.startAng) }
      F.applyXf(); F.redrawOverlay()
      return
    }
    if (selStart.current) {
      const [dx, dy] = F.screenToDoc(cx, cy)
      const sx = selStart.current.x, sy = selStart.current.y
      setSelection({ x: Math.min(sx,dx), y: Math.min(sy,dy), w: Math.abs(dx-sx), h: Math.abs(dy-sy) })
      return
    }
    if (lassoPts.current) {
      const [dx, dy] = F.screenToDoc(cx, cy)
      const last = lassoPts.current[lassoPts.current.length-1]
      if (!last || Math.hypot(dx-last.x, dy-last.y) > 2) lassoPts.current.push({ x: dx, y: dy })
      F.drawCursor(cx, cy)
      return
    }

    const t = toolRef.current
    if (isDrawing.current && e.pointerId === activePtrId.current && (t === 'brush' || t === 'eraser')) {
      e.preventDefault()
      // Stylus/touch devices fire at 120–240 Hz but the browser delivers one
      // pointermove per frame; getCoalescedEvents() recovers the dropped samples
      // so fast curves keep their shape instead of becoming straight chords.
      const ev = e.nativeEvent as PointerEvent
      const coalesced = typeof ev.getCoalescedEvents === 'function' ? ev.getCoalescedEvents() : []
      const samples = coalesced.length ? coalesced : [ev]
      for (const ce of samples) {
        const csx = ce.clientX - rect.left, csy = ce.clientY - rect.top
        penTiltRef.current = ce.pointerType === 'pen' ? F.tiltFactor(ce) : 0
        if (maskStroke.current) F.extendMaskStroke(csx, csy, F.samplePressure(ce.pointerType, ce.pressure, csx, csy, ce.timeStamp))
        else F.extendBrushStroke(csx, csy, F.samplePressure(ce.pointerType, ce.pressure, csx, csy, ce.timeStamp))
      }
      F.reportInput(e) // refresh the device indicator once for the whole batch
    }
  }


  function onPointerUp(e: React.PointerEvent) {
    if (toolGesture.current) {
      toolGesture.current = false
      const rect = canvasRef.current?.getBoundingClientRect()
      const h = getTool(toolIdRef.current)
      if (rect && h?.onUp) h.onUp(F.makeToolCtx(), F.toolPointer(e, e.clientX - rect.left, e.clientY - rect.top))
      activePtrId.current = null
      return
    }
    // Zoom tool: a click without a real drag = single zoom step (in / out by button).
    if (zoomDrag.current) {
      const z = zoomDrag.current; zoomDrag.current = null
      if (!z.moved) F.zoomAtPoint(z.x0, z.y0, z.button === 2 ? 1/1.4 : 1.4)
      return
    }
    if (e.pointerType === 'touch') {
      touchPts.current.delete(e.pointerId)
      // End the gesture once fewer than two fingers remain. Any leftover finger
      // is left idle (it won't resume drawing) until it too lifts.
      if (touchPts.current.size < 2) gesture.current = null
    }
    if (gesture.current) return
    if (activePtrId.current !== null && e.pointerId !== activePtrId.current) return
    if (isDrawing.current) {
      const t = toolRef.current
      if (t === 'brush' || t === 'eraser') { if (maskStroke.current) F.mergeMaskStroke(); else F.mergeBrushStroke(t === 'eraser') }
    }
    // Commit pending selections
    if (selStart.current && selection) F.commitShapeSelection(selection, toolRef.current === 'ellipse-sel')
    if (lassoPts.current) { F.commitLasso(lassoPts.current); lassoPts.current = null }
    isDrawing.current = false
    dragPan.current   = null
    dragRot.current   = null
    xfDrag.current    = null
    cropDrag.current  = null
    selStart.current  = null
    activePtrId.current = null
    velPrev.current   = null
    penTiltRef.current = 0
  }

  return { beginGesture, updateGesture, commitText, onPointerDown, onPointerMove, onPointerUp }
}
