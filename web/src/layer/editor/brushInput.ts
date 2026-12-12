import { Brush, Pencil } from 'lucide-react'
import { findInTree } from '../model/tree'
import { VERT_COMP } from '../renderer/shaders'
import type { EditorState, EditorApi } from './context'

export function makeBrushInput(S: EditorState, F: EditorApi) {
  const { activeRef, canvasRef, compositeScissor, dabCarry, docSize, fgRef, glRef, inputKindRef, inputPressureRef, isDrawing, lastDabIdx, lastPressurePush, layersRef, maskBase, maskStroke, penTiltRef, pressureSensRef, pushColorHistory, rawPt, selMask, setInputKind, setInputPressure, smoothPt, stabilizerRef, strokeBBox, strokeCanvasRef, strokeDirty, strokeDocPts, strokeFlushes, strokePreviewRef, strokeRaf, strokeTexRef, velPrev, vsRef } = S
                  // latest Apple-Pencil tilt 0..1

  // Apple-Pencil-style tilt → 0 (upright) … 1 (laid flat). Broadens the dab for a
  // "shading with the side of the pencil" effect when the brush opts in.
  function tiltFactor(e: { tiltX?: number; tiltY?: number; altitudeAngle?: number }): number {
    if (typeof e.altitudeAngle === 'number') {
      // altitudeAngle: π/2 = perpendicular (upright), 0 = flat on the surface.
      return Math.max(0, Math.min(1, 1 - e.altitudeAngle / (Math.PI / 2)))
    }
    const tx = e.tiltX ?? 0, ty = e.tiltY ?? 0
    const tilt = Math.min(90, Math.hypot(tx, ty)) // 0..90°
    return Math.max(0, Math.min(1, tilt / 90))
  }


  // Pure pressure mapping for one sample - safe to call per coalesced event.
  // sx/sy are screen px, used only for the finger/mouse velocity fallback.
  function samplePressure(
    pointerType: string, rawPressure: number, sx: number, sy: number, now: number,
  ): number {
    if (pointerType === 'pen') {
      velPrev.current = null
      if (!pressureSensRef.current) return 1.0
      const raw = Math.max(0.05, Math.min(1.0, rawPressure || 0.5))
      // Soft curve (ease) for a more natural taper.
      return Math.max(0.05, Math.pow(raw, 0.85))
    }
    // Finger / mouse: no hardware pressure → synthesise from speed (fast = thin)
    // so strokes still taper. Disabled when pressure sensitivity is off.
    if (!pressureSensRef.current) { velPrev.current = null; return 1.0 }
    const prev = velPrev.current
    velPrev.current = { x: sx, y: sy, t: now }
    if (!prev) return 0.65 // gentle start
    const dist  = Math.hypot(sx - prev.x, sy - prev.y)
    const dt    = Math.max(1, now - prev.t)
    const speed = dist / dt // px per ms
    const target = Math.max(0.25, Math.min(1, 1 - speed * 0.18))
    // Ease toward the target so width changes smoothly, not abruptly.
    return inputPressureRef.current + (target - inputPressureRef.current) * 0.5
  }

  function reportInput(e: React.PointerEvent, force = false) {
    const kind = e.pointerType === 'pen' ? 'pen' : e.pointerType === 'touch' ? 'touch' : 'mouse'
    if (inputKindRef.current !== kind) { inputKindRef.current = kind; setInputKind(kind) }
    const p = kind === 'pen'
      ? Math.max(0.05, Math.min(1, e.pressure || 0.5))
      : inputPressureRef.current
    inputPressureRef.current = p
    const now = e.timeStamp || performance.now()
    if (force || now - lastPressurePush.current > 120) {
      lastPressurePush.current = now
      setInputPressure(p)
    }
  }


  // Pressure for the initial pointerdown sample (also primes the indicator).
  function getEffectivePressure(e: React.PointerEvent): number {
    reportInput(e, true)   // pointerdown → flush the indicator immediately
    velPrev.current = null
    penTiltRef.current = e.pointerType === 'pen' ? tiltFactor(e.nativeEvent as PointerEvent) : 0
    const now = (e.nativeEvent as PointerEvent).timeStamp || 0
    const rect = canvasRef.current?.getBoundingClientRect()
    const sx = e.clientX - (rect?.left ?? 0), sy = e.clientY - (rect?.top ?? 0)
    return samplePressure(e.pointerType, e.pressure, sx, sy, now)
  }


  function initBrushStroke(cx: number, cy: number, erase: boolean, pressure: number) {
    const gl = glRef.current
    if (!gl) return
    const id = activeRef.current
    if (!id) return
    const { w, h } = docSize.current
    F.ensureStrokeTex(gl, w, h)
    const [dx, dy] = F.screenToDoc(cx, cy)
    smoothPt.current = { x: dx, y: dy }
    rawPt.current    = { x: dx, y: dy }
    strokeDocPts.current = [{ x: dx, y: dy, p: pressure }]
    strokePreviewRef.current = { layerId: id, isErase: erase }
    strokeFlushes.current = 0       // first composite is full (establishes baseline)
    compositeScissor.current = null
    F.stampStroke(erase, true)      // clear + first dab
    F.uploadStrokeDirty(gl)          // immediate upload for tap responsiveness
    F.renderComposite()
    strokeFlushes.current = 1
  }


  // ── Stroke stabilizer ──────────────────────────────────────────────────────
  // "Pulled-string" model: the brush trails the cursor on a string whose length
  // grows with the stabilizer setting. The brush only advances when the cursor is
  // farther away than that length, so jitter inside the slack is absorbed and the
  // resulting path is far smoother than a per-sample average - yet corners stay
  // crisp because the brush is pulled straight toward the cursor, never overshoots.
  // The length is expressed in *screen* pixels (converted to doc space via zoom)
  // so the lag feels identical at every zoom level. Returns the new brush point,
  // or null when the cursor is still within the slack (no dab needed).
  function stabilizeStep(rawX: number, rawY: number): { x: number; y: number } | null {
    rawPt.current = { x: rawX, y: rawY }
    const s = Math.max(0, Math.min(100, stabilizerRef.current)) / 100
    const b = smoothPt.current
    if (!b) { smoothPt.current = { x: rawX, y: rawY }; return { x: rawX, y: rawY } }
    if (s <= 0) { smoothPt.current = { x: rawX, y: rawY }; return { x: rawX, y: rawY } }
    // s² ramps gently at low settings; ~70px max lag on screen at 100%.
    const pull = (s * s * 70) / Math.max(vsRef.current.zoom, 0.01)
    const dx = rawX - b.x, dy = rawY - b.y
    const dist = Math.hypot(dx, dy)
    if (dist <= pull) return null            // cursor inside the slack → brush holds
    // Advance the brush so it sits exactly `pull` behind the cursor, eased a touch
    // (0.75) so a high setting also damps the residual motion for extra smoothness.
    const move = (dist - pull) * 0.75
    const nx = b.x + (dx / dist) * move
    const ny = b.y + (dy / dist) * move
    smoothPt.current = { x: nx, y: ny }
    return { x: nx, y: ny }
  }


  // At stroke end, walk the brush the rest of the way to the final cursor so the
  // line lands where the user lifted instead of stopping short of it (the classic
  // failing of a lagging stabilizer). Emits intermediate points via `push`.
  function stabilizerCatchUp(push: (x: number, y: number) => void) {
    const raw = rawPt.current, b = smoothPt.current
    if (!raw || !b) return
    const dx = raw.x - b.x, dy = raw.y - b.y
    const dist = Math.hypot(dx, dy)
    if (dist < 0.75) return
    const steps = Math.min(48, Math.max(1, Math.ceil(dist / 18)))
    for (let i = 1; i <= steps; i++) { const f = i / steps; push(b.x + dx * f, b.y + dy * f) }
    smoothPt.current = { x: raw.x, y: raw.y }
  }


  function extendBrushStroke(cx: number, cy: number, pressure: number) {
    const gl = glRef.current
    if (!gl || !strokePreviewRef.current) return
    const [dx, dy] = F.screenToDoc(cx, cy)
    const pt = stabilizeStep(dx, dy)
    if (!pt) return                          // within the string slack → nothing to draw yet
    strokeDocPts.current.push({ x: pt.x, y: pt.y, p: pressure })
    // Cheap: stamp only the new segment; the GPU upload + recomposite are batched
    // to one per animation frame, so many coalesced samples cost a single redraw.
    F.stampStroke(strokePreviewRef.current.isErase, false)
    F.scheduleStrokeFlush()
  }


  function mergeBrushStroke(erase: boolean) {
    const pts = strokeDocPts.current
    const id  = activeRef.current
    if (!erase) pushColorHistory(fgRef.current)   // record the colour actually painted with
    if (!id || pts.length === 0) { clearBrushStroke(); return }
    const activeLayer = findInTree(layersRef.current, id)
    if (!activeLayer || activeLayer.locked) { clearBrushStroke(); return }

    const sc = strokeCanvasRef.current
    if (!sc) { clearBrushStroke(); return }

    // Stabilizer catch-up: extend the lagging line to the final cursor position.
    const lastP = pts[pts.length - 1]?.p ?? 1
    stabilizerCatchUp((x, y) => strokeDocPts.current.push({ x, y, p: lastP }))
    // Cancel any pending frame and stamp whatever tail hasn't been stamped yet
    // (including the final spline segment), so the offscreen canvas holds the
    // complete stroke before we read it back.
    if (strokeRaf.current != null) { cancelAnimationFrame(strokeRaf.current); strokeRaf.current = null }
    F.stampStroke(erase, false, true)

    const { w: docW, h: docH } = docSize.current
    const ctx = sc.getContext('2d')!

    // Restrict everything (readback, blend, undo snapshot) to the rectangle the
    // stroke actually touched: a small dab on a large canvas costs O(brush-area).
    const b = strokeBBox.current
    const bx0 = b ? Math.max(0, Math.floor(b.x0)) : 0
    const by0 = b ? Math.max(0, Math.floor(b.y0)) : 0
    const bx1 = b ? Math.min(docW, Math.ceil(b.x1)) : docW
    const by1 = b ? Math.min(docH, Math.ceil(b.y1)) : docH
    const bw = bx1 - bx0, bh = by1 - by0
    if (bw <= 0 || bh <= 0) { clearBrushStroke(); return }

    // Canvas2D data is top-to-bottom; with VERT_COMP, textures store doc-top at t=0 → no Y-flip needed
    const strokeImg = new Uint8Array(ctx.getImageData(bx0, by0, bw, bh).data.buffer)

    const currentPx = F.readTex(id)
    const sel = selMask.current
    const lockA = !!activeLayer.lockAlpha   // lock transparent pixels → preserve alpha
    if (currentPx) {
      // History: the pre-stroke pixels of the touched rect only (dirty-rect undo).
      const undoPx = F.cropPixels(currentPx, docW, bx0, by0, bw, bh)
      if (erase && !lockA) {   // transparency locked → erasing can't change alpha
        for (let y = 0; y < bh; y++) {
          for (let x = 0; x < bw; x++) {
            const di = ((by0 + y) * docW + (bx0 + x)) << 2
            const cov = sel ? sel[di >> 2] / 255 : 1   // graded (feathered) selection
            if (cov <= 0) continue
            const ea = (strokeImg[(y * bw + x) * 4 + 3] / 255) * cov
            if (ea > 0) currentPx[di+3] = Math.max(0, currentPx[di+3] - Math.round(ea * 255))
          }
        }
      } else if (!erase) {
        for (let y = 0; y < bh; y++) {
          for (let x = 0; x < bw; x++) {
            const si = (y * bw + x) << 2
            const di = ((by0 + y) * docW + (bx0 + x)) << 2
            const cov = sel ? sel[di >> 2] / 255 : 1
            if (cov <= 0) continue
            const sA = (strokeImg[si+3] / 255) * cov
            if (sA < 0.001) continue
            const origA = currentPx[di+3]
            if (lockA && origA === 0) continue   // no painting onto transparent areas
            const sR = strokeImg[si], sG = strokeImg[si+1], sB = strokeImg[si+2]
            const dA = origA / 255
            const outA = sA + dA * (1 - sA)
            if (outA < 0.0001) { currentPx[di+3] = 0; continue }
            currentPx[di]   = Math.round((sR*sA + currentPx[di]  *dA*(1-sA))/outA)
            currentPx[di+1] = Math.round((sG*sA + currentPx[di+1]*dA*(1-sA))/outA)
            currentPx[di+2] = Math.round((sB*sA + currentPx[di+2]*dA*(1-sA))/outA)
            currentPx[di+3] = lockA ? origA : Math.round(outA * 255)   // keep alpha when locked
          }
        }
      }
      F.writeTex(id, currentPx)
      F.pushUndoEntry({ kind: 'px', id, x: bx0, y: by0, w: bw, h: bh, px: undoPx })
    }
    clearBrushStroke()
  }


  function clearBrushStroke() {
    if (strokeRaf.current != null) { cancelAnimationFrame(strokeRaf.current); strokeRaf.current = null }
    strokeDocPts.current = []
    strokePreviewRef.current = null
    lastDabIdx.current = -1
    dabCarry.current   = 0
    strokeDirty.current = null
    strokeBBox.current  = null
    compositeScissor.current = null
    strokeFlushes.current = 0
    // Clear strokeTex to transparent so it doesn't appear in next renderComposite
    const gl  = glRef.current
    const tex = strokeTexRef.current
    const sc  = strokeCanvasRef.current
    if (gl && tex && sc) {
      const ctx = sc.getContext('2d')!
      ctx.clearRect(0, 0, sc.width, sc.height)
      F.uploadStrokeTex(gl, sc.width, sc.height)
      // Preview pass is gone now (strokePreviewRef nulled above) → recomposite once
      // so the on-screen result is the baked pixels only, not baked + preview.
      F.renderComposite()
    }
  }


  // ── Mask painting ───────────────────────────────────────────────────────────
  // Reuses the dab stamping (strokeCanvas) but blends the stroke's coverage onto
  // the mask texture each frame from a base snapshot, so overlapping dabs don't
  // over-accumulate. Brush hides (toward black), eraser reveals (toward white).
  function blendMaskPreview() {
    const sc = strokeCanvasRef.current, ms = maskStroke.current, mb = maskBase.current
    if (!sc || !ms || !mb) return
    const { w, h } = docSize.current
    // Only the stroke's bounding box needs re-blending - each frame restarts from
    // the base snapshot, so the region is the whole stroke so far, not the doc.
    const b = strokeBBox.current
    const bx0 = b ? Math.max(0, Math.floor(b.x0)) : 0
    const by0 = b ? Math.max(0, Math.floor(b.y0)) : 0
    const bx1 = b ? Math.min(w, Math.ceil(b.x1)) : w
    const by1 = b ? Math.min(h, Math.ceil(b.y1)) : h
    const bw = bx1 - bx0, bh = by1 - by0
    if (bw <= 0 || bh <= 0) return
    const stroke = sc.getContext('2d')!.getImageData(bx0, by0, bw, bh).data
    const out = new Uint8Array(bw * bh * 4)
    for (let y = 0; y < bh; y++) {
      for (let x = 0; x < bw; x++) {
        const si = (y * bw + x) * 4
        const di = ((by0 + y) * w + (bx0 + x)) * 4
        const a = stroke[si+3] / 255
        let v = mb[di]
        if (a > 0) v = ms.hide ? v*(1-a) : v + a*(255-v)
        out[si] = out[si+1] = out[si+2] = v; out[si+3] = 255
      }
    }
    F.writeTexRect(ms.maskId, bx0, by0, bw, bh, out)
  }

  function initMaskStroke(cx: number, cy: number, erase: boolean, pressure: number) {
    const gl = glRef.current; if (!gl) return
    const id = activeRef.current; if (!id) return
    const { w, h } = docSize.current
    F.ensureStrokeTex(gl, w, h)
    const base = F.readTex(F.maskKey(id)); if (!base) return
    maskBase.current = base
    maskStroke.current = { maskId: F.maskKey(id), hide: !erase }
    const [dx, dy] = F.screenToDoc(cx, cy)
    smoothPt.current = { x: dx, y: dy }
    rawPt.current    = { x: dx, y: dy }
    strokeDocPts.current = [{ x: dx, y: dy, p: pressure }]
    F.stampStroke(false, true)  // stamp on strokeCanvas (color ignored; alpha = coverage)
    blendMaskPreview()
  }

  function extendMaskStroke(cx: number, cy: number, pressure: number) {
    if (!maskStroke.current) return
    const [dx, dy] = F.screenToDoc(cx, cy)
    const pt = stabilizeStep(dx, dy)
    if (!pt) return
    strokeDocPts.current.push({ x: pt.x, y: pt.y, p: pressure })
    F.stampStroke(false, false)
    blendMaskPreview()
  }

  function mergeMaskStroke() {
    const ms = maskStroke.current, mb = maskBase.current
    if (ms && mb) {
      // Stabilizer catch-up: complete the line to the final cursor before committing.
      const lastP = strokeDocPts.current[strokeDocPts.current.length - 1]?.p ?? 1
      stabilizerCatchUp((x, y) => strokeDocPts.current.push({ x, y, p: lastP }))
      F.stampStroke(false, false, true)
      blendMaskPreview()          // commit final blended mask
      // History = pre-stroke mask pixels of the touched rect (dirty-rect undo).
      const b = strokeBBox.current
      if (b) F.pushUndoRect(ms.maskId, mb, b)
    }
    clearMaskStroke()
  }

  function clearMaskStroke() {
    maskStroke.current = null; maskBase.current = null
    strokeDocPts.current = []; lastDabIdx.current = -1; dabCarry.current = 0; strokeDirty.current = null; strokeBBox.current = null
    const sc = strokeCanvasRef.current
    if (sc) sc.getContext('2d')!.clearRect(0, 0, sc.width, sc.height)
  }


  // Discard an in-progress stroke (e.g. a 2nd finger turned it into a gesture).
  // The layer texture is untouched until merge and history is only pushed at
  // merge time, so dropping the preview is all there is to do.
  function abortBrushStroke() {
    clearBrushStroke()
    clearMaskStroke()
    isDrawing.current = false
  }

  return { tiltFactor, samplePressure, reportInput, getEffectivePressure, initBrushStroke, stabilizeStep, stabilizerCatchUp, extendBrushStroke, mergeBrushStroke, clearBrushStroke, blendMaskPreview, initMaskStroke, extendMaskStroke, mergeMaskStroke, clearMaskStroke, abortBrushStroke }
}
