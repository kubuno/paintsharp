import { Brush, Lasso } from 'lucide-react'
import type { ToolContext, ToolPointer } from '../tools/handlers'
import { findInTree } from '../model/tree'
import type { EditorState, EditorApi } from './context'

export function makeToolBridge(S: EditorState, F: EditorApi) {
  const { activeRef, bgColor, brushFlow, brushHard, brushOpac, bsRef, cursorPt, docSize, fgRef, lassoPts, layersRef, overlayRef, pushColorHistory, selMask, selModeRef, selection, setFgColor, setThumbNonce, setToolStatus, toolPreview, toolRef, vsRef } = S

  /**
   * Builds the narrow surface tools are allowed to touch. Rebuilt per event so a
   * tool always sees current values without holding on to refs of its own.
   */
  function makeToolCtx(): ToolContext {
    return {
      docW: docSize.current.w,
      docH: docSize.current.h,
      layers: layersRef.current,
      activeId: activeRef.current,
      layerById: id => findInTree(layersRef.current, id),

      readTex: F.readTex, readTexRect: F.readTexRect, writeTex: F.writeTex, writeTexRect: F.writeTexRect,
      pushUndo: F.pushUndo, pushUndoRect: F.pushUndoRect,

      selection: selMask.current,
      setSelection: F.setSelectionMask,
      combineSelection: (mask, mode) => {
        selModeRef.current = mode
        F.setSelectionMask(F.combineSelection(mask))
      },
      selectModeFor: p => F.selModeFromEvent(p),

      foreground: fgRef.current,
      background: bgColor,
      setForeground: hex => { setFgColor(hex); pushColorHistory(hex) },
      brushSize: bsRef.current,
      brushHardness: brushHard,
      brushOpacity: brushOpac,
      brushFlow: brushFlow,

      zoom: vsRef.current.zoom,
      screenToDoc: F.screenToDoc, docToScreen: F.docToScreen,

      invalidate: () => { F.renderComposite(); setThumbNonce(v => v + 1) },
      repaintOverlay,
      setPreview: draw => { toolPreview.current = draw; repaintOverlay() },
      setStatus: setToolStatus,
    }
  }


  /** Normalises a pointer event into the sample tools receive. */
  function toolPointer(e: React.PointerEvent, sx: number, sy: number): ToolPointer {
    const [x, y] = F.screenToDoc(sx, sy)
    return {
      sx, sy, x, y,
      pressure: e.pointerType === 'mouse' ? 0.5 : (e.pressure || 0.5),
      altKey: e.altKey, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, metaKey: e.metaKey,
      button: e.button, pointerType: e.pointerType,
    }
  }


  // ── Brush cursor overlay ──────────────────────────────────────────────────
  /**
   * Clears the overlay and returns a context whose units are CSS pixels while the
   * backing store stays at device resolution - that is what keeps thin strokes
   * crisp on HiDPI screens.
   */
  function overlayCtx(): CanvasRenderingContext2D | null {
    const ov = overlayRef.current
    if (!ov) return null
    const ctx = ov.getContext('2d')
    if (!ctx) return null
    const dpr = ov.width / Math.max(1, ov.offsetWidth)
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, ov.width, ov.height)
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    return ctx
  }

  /** Redraws the overlay at the remembered cursor position. */
  function repaintOverlay() {
    const p = cursorPt.current
    drawCursor(p?.x ?? -9999, p?.y ?? -9999)
  }


  function drawCursor(cx: number, cy: number) {
    if (cx > -9000) cursorPt.current = { x: cx, y: cy }
    const ctx = overlayCtx()
    if (!ctx) return
    F.drawPixelGrid(ctx)
    F.drawSelectionOverlay(ctx)   // active pixel selection (always visible)
    F.drawTransformOverlay(ctx)   // free-transform box stays visible while hovering
    F.drawCropOverlay(ctx)
    toolPreview.current?.(ctx)   // live preview owned by the active tool
    // Lasso in-progress polyline (doc points → screen, plus the live cursor segment)
    if (lassoPts.current && lassoPts.current.length) {
      ctx.beginPath()
      lassoPts.current.forEach((p,i)=>{ const [sxp,syp]=F.docToScreen(p.x,p.y); if(i===0)ctx.moveTo(sxp,syp); else ctx.lineTo(sxp,syp) })
      ctx.lineTo(cx,cy)
      ctx.strokeStyle='rgba(90,160,255,0.95)'; ctx.lineWidth=1; ctx.setLineDash([4,3]); ctx.stroke(); ctx.setLineDash([])
    }

    const t = toolRef.current
    if (t === 'hand' || t === 'eyedrop' || t === 'zoom' || t === 'rotate') return

    // Every cursor is stroked twice - a dark halo then a light core - so it stays
    // readable over white paper as well as over a dark image. A single white
    // crosshair simply vanished on a light document.
    // Odd-width strokes are snapped to the half-pixel grid: on a 1× screen an
    // unsnapped 1px line straddles two pixels and renders as two grey ones.
    const snap = (v: number) => Math.round(v) + 0.5
    const twoPass = (path: () => void, core = 'rgba(255,255,255,0.95)') => {
      ctx.lineJoin = 'round'; ctx.lineCap = 'round'
      ctx.strokeStyle = 'rgba(0,0,0,0.75)'; ctx.lineWidth = 3; path(); ctx.stroke()
      ctx.strokeStyle = core;               ctx.lineWidth = 1; path(); ctx.stroke()
    }

    if (t === 'brush' || t === 'eraser') {
      const r = Math.max(2, (bsRef.current / 2) * vsRef.current.zoom)
      twoPass(() => { ctx.beginPath(); ctx.arc(cx, cy, r, 0, Math.PI * 2) })
      // A small centre cross marks the exact sample point.
      const sx = snap(cx), sy = snap(cy)
      twoPass(() => {
        ctx.beginPath()
        ctx.moveTo(sx - 4, sy); ctx.lineTo(sx + 4, sy)
        ctx.moveTo(sx, sy - 4); ctx.lineTo(sx, sy + 4)
      })
    } else {
      const sx = snap(cx), sy = snap(cy)
      twoPass(() => {
        ctx.beginPath()
        ctx.moveTo(sx - 9, sy); ctx.lineTo(sx - 2, sy)
        ctx.moveTo(sx + 2, sy); ctx.lineTo(sx + 9, sy)
        ctx.moveTo(sx, sy - 9); ctx.lineTo(sx, sy - 2)
        ctx.moveTo(sx, sy + 2); ctx.lineTo(sx, sy + 9)
      })
    }

    // Draw selection rect if active (as a quad so it tracks canvas rotation).
    const sel = selection
    if (sel) {
      const c0 = F.docToScreen(sel.x, sel.y)
      const c1 = F.docToScreen(sel.x + sel.w, sel.y)
      const c2 = F.docToScreen(sel.x + sel.w, sel.y + sel.h)
      const c3 = F.docToScreen(sel.x, sel.y + sel.h)
      ctx.strokeStyle = 'rgba(100,180,255,0.9)'; ctx.lineWidth = 1
      ctx.setLineDash([5,3])
      ctx.beginPath()
      ctx.moveTo(c0[0], c0[1]); ctx.lineTo(c1[0], c1[1])
      ctx.lineTo(c2[0], c2[1]); ctx.lineTo(c3[0], c3[1]); ctx.closePath()
      ctx.stroke(); ctx.setLineDash([])
    }
  }


  /** Pointer left the canvas: drop the cursor but keep selection/crop guides. */
  function clearCursor() {
    cursorPt.current = null
    repaintOverlay()
  }

  return { makeToolCtx, toolPointer, overlayCtx, repaintOverlay, drawCursor, clearCursor }
}
