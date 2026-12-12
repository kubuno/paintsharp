import { layerApi, type LayerStructureItem } from '../../api'
import { glFB } from '../renderer/glUtils'
import { ADJUST_ZERO } from '../imaging/adjustments'
import { FILTER_ZERO } from '../imaging/filters'
import type { UndoEntry, DocEntry } from './types'
import type { EditorState, EditorApi } from './context'

export function makeHistory(S: EditorState, F: EditorApi) {
  const { UNDO_MAX_BYTES, UNDO_MAX_ENTRIES, activeRef, adjBaseRef, clipboardRef, docId, docSize, embedded, fbPair, fbPoolAll, fbPoolFree, filtBaseRef, glRef, lastSelMask, layersRef, pngCache, redoStack, saveMut, selCanvas, selMask, selPathRef, setActiveId, setAdjGray, setAdjInvert, setAdjust, setCropRect, setDocDims, setFilter, setHasSel, setLayers, setRedoCount, setSelection, setTextEdit, setTextValue, setThumbNonce, setUndoCount, strokeCanvasRef, strokeTexRef, texVersion, textures, undoStack, xfActive, xfDrag, xfSnap } = S

  // Undo/Redo stacks. Entries snapshot only the touched sub-rectangle of a layer
  // (a brush stroke stores its bounding box, not the whole document), bounded by
  // a total byte budget instead of a tiny fixed depth - cheap strokes go deep,
  // whole-layer ops (fills, filters) evict older history sooner.
  const entryBytes = (e: UndoEntry): number =>
    e.kind === 'px' ? e.px.byteLength : e.texes.reduce((s, t) => s + t.px.byteLength, 0)


  // ── Undo / Redo (dirty-rect entries under a byte budget) ─────────────────
  function trimUndo() {
    let bytes = undoStack.current.reduce((s, e) => s + entryBytes(e), 0)
    while (undoStack.current.length > 1 &&
           (undoStack.current.length > UNDO_MAX_ENTRIES || bytes > UNDO_MAX_BYTES)) {
      bytes -= entryBytes(undoStack.current.shift()!)
    }
  }


  function pushUndoEntry(e: UndoEntry) {
    undoStack.current.push(e)
    trimUndo()
    redoStack.current = []
    setUndoCount(undoStack.current.length)
    setRedoCount(0)
  }


  // Full-layer snapshot - for operations that may touch the whole layer
  // (fill, filters, adjustments, transforms, text…).
  function pushUndo(targetId?: string) {
    const id = targetId ?? activeRef.current
    if (!id) return
    const px = F.readTex(id)
    if (!px) return
    const { w, h } = docSize.current
    pushUndoEntry({ kind: 'px', id, x: 0, y: 0, w, h, px })
  }


  // Rect snapshot cut out of a pre-stroke full-layer snapshot: history for a
  // brush stroke costs O(stroke area), so dozens of strokes fit where a single
  // whole-document snapshot used to.
  function pushUndoRect(id: string, snap: Uint8Array, bbox: { x0: number; y0: number; x1: number; y1: number }) {
    const { w: docW, h: docH } = docSize.current
    const x0 = Math.max(0, Math.floor(bbox.x0)), y0 = Math.max(0, Math.floor(bbox.y0))
    const x1 = Math.min(docW, Math.ceil(bbox.x1)), y1 = Math.min(docH, Math.ceil(bbox.y1))
    const w = x1 - x0, h = y1 - y0
    if (w <= 0 || h <= 0) return
    pushUndoEntry({ kind: 'px', id, x: x0, y: y0, w, h, px: F.cropPixels(snap, docW, x0, y0, w, h) })
  }


  /** Whole-document snapshot: geometry, every texture, and the layer tree. */
  function captureDocState(): DocEntry {
    const { w, h } = docSize.current
    const texes: { id: string; px: Uint8Array }[] = []
    for (const id of [...textures.current.keys()]) {
      const px = F.readTex(id)
      if (px) texes.push({ id, px })
    }
    return {
      kind: 'doc', w, h, texes,
      layers: JSON.parse(JSON.stringify(layersRef.current)) as LayerStructureItem[],
      activeId: activeRef.current,
    }
  }


  /** Reinstates a snapshot: dimensions, GPU resources, textures and the tree. */
  function restoreDocState(s: DocEntry) {
    const gl = glRef.current; if (!gl) return
    // Anything that references the outgoing geometry has to go first.
    if (xfActive.current) { xfActive.current = false; xfSnap.current = null; xfDrag.current = null }
    setTextEdit(null); setTextValue('')
    adjBaseRef.current = null; filtBaseRef.current = null
    setAdjust(ADJUST_ZERO); setAdjInvert(false); setAdjGray(false); setFilter(FILTER_ZERO)
    F.clearBrushStroke(); F.clearMaskStroke()
    selMask.current = null; lastSelMask.current = null; selCanvas.current = null; selPathRef.current = null
    setHasSel(false); setSelection(null); setCropRect(null)
    clipboardRef.current = null
    pngCache.current.clear()

    docSize.current = { w: s.w, h: s.h }
    setDocDims({ w: s.w, h: s.h })

    // Drop textures the snapshot does not know about (layers added afterwards).
    const keep = new Set(s.texes.map(t => t.id))
    for (const id of [...textures.current.keys()]) {
      if (keep.has(id)) continue
      const tex = textures.current.get(id)
      if (tex) gl.deleteTexture(tex)
      textures.current.delete(id)
    }
    for (const { id, px } of s.texes) {
      const old = textures.current.get(id)
      if (old) gl.deleteTexture(old)
      textures.current.delete(id)
      F.createTex(gl, id, s.w, s.h)
      gl.bindTexture(gl.TEXTURE_2D, textures.current.get(id)!)
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, s.w, s.h, gl.RGBA, gl.UNSIGNED_BYTE, px)
      texVersion.current.set(id, (texVersion.current.get(id) ?? 0) + 1)
    }

    fbPair.current = [glFB(gl, s.w, s.h), glFB(gl, s.w, s.h)]
    fbPoolAll.current.forEach(f => { gl.deleteFramebuffer(f.fb); gl.deleteTexture(f.tex) })
    fbPoolAll.current = []; fbPoolFree.current = []
    if (strokeTexRef.current) { gl.deleteTexture(strokeTexRef.current); strokeTexRef.current = null }
    if (strokeCanvasRef.current) { strokeCanvasRef.current.width = s.w; strokeCanvasRef.current.height = s.h }

    setLayers(s.layers)
    layersRef.current = s.layers
    setActiveId(s.activeId)
    activeRef.current = s.activeId

    F.renderComposite()
    setThumbNonce(v => v + 1)
    F.fitToScreen()

    if (!embedded && docId) {
      layerApi.updateDoc(docId, { width: s.w, height: s.h }).catch(() => {})
      saveMut.mutate(F.buildSaveStructure())
    }
  }


  function undo() {
    const entry = undoStack.current.pop()
    if (!entry) return
    if (entry.kind === 'doc') {
      redoStack.current.push(captureDocState())
      restoreDocState(entry)
    } else {
      // Save the same rect's current pixels for redo.
      const cur = F.readTexRect(entry.id, entry.x, entry.y, entry.w, entry.h)
      if (cur) redoStack.current.push({ ...entry, px: cur })
      F.writeTexRect(entry.id, entry.x, entry.y, entry.w, entry.h, entry.px)
    }
    setUndoCount(undoStack.current.length)
    setRedoCount(redoStack.current.length)
  }


  function redo() {
    const entry = redoStack.current.pop()
    if (!entry) return
    if (entry.kind === 'doc') {
      undoStack.current.push(captureDocState())
      restoreDocState(entry)
    } else {
      const cur = F.readTexRect(entry.id, entry.x, entry.y, entry.w, entry.h)
      if (cur) undoStack.current.push({ ...entry, px: cur })
      F.writeTexRect(entry.id, entry.x, entry.y, entry.w, entry.h, entry.px)
    }
    setUndoCount(undoStack.current.length)
    setRedoCount(redoStack.current.length)
  }

  return { entryBytes, trimUndo, pushUndoEntry, pushUndo, pushUndoRect, captureDocState, restoreDocState, undo, redo }
}
