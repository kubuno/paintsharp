import { pickImageFile } from '@kubuno/sdk'
import { Brush, Crop, Layers } from 'lucide-react'
import { layerApi, type LayerStructureItem } from '../../api'
import { BLEND_INT } from '../model/blend'
import { findInTree, mapTree, removeFromTree, leaves, allNodes, insertNode, isDescendant } from '../model/tree'
import { glFB } from '../renderer/glUtils'
import { BRUSH_PRESETS, extractDyn } from '../paint/brushPresets'
import { ADJUST_ZERO } from '../imaging/adjustments'
import { ADJ_BY_KIND, defaultAdjustment, type AdjustmentKind } from '../model/adjustmentLayers'
import { FILTER_ZERO } from '../imaging/filters'
import type { DocOp } from './types'
import { newId } from './helpers'
import type { EditorState, EditorApi } from './context'

export function makeLayerOps(S: EditorState, F: EditorApi) {
  const { activeRef, adjBaseRef, clipboardRef, cropRectRef, docId, docSize, embedded, fbPair, fbPoolAll, fbPoolFree, filtBaseRef, glRef, lastSelMask, lastSrc, layersRef, nudgeTimer, pngCache, progComp, quadVAO, saveMut, selCanvas, selMask, selPathRef, setActiveId, setAdjGray, setAdjInvert, setAdjust, setBrushDyn, setBrushFlow, setBrushHard, setBrushPreset, setBrushSize, setCropRect, setDocDims, setEditingMask, setFilter, setHasSel, setLayers, setSelection, setTextEdit, setTextValue, setThumbNonce, setTool, sizeTouched, soloMemory, strokeCanvasRef, strokeTexRef, t, texVersion, textures, xfActive, xfDrag, xfSnap } = S
 // eslint-disable-line react-hooks/exhaustive-deps

  // ── Layer management ──────────────────────────────────────────────────────
  // Keep the background ("Fond") pinned to the bottom of the root list.
  const pinBackground = (nodes: LayerStructureItem[]): LayerStructureItem[] => {
    const i = nodes.findIndex(n => n.name === 'Fond')
    if (i < 0 || i === nodes.length - 1) return nodes
    const n = [...nodes]; const [bg] = n.splice(i, 1); n.push(bg); return n
  }


  function addLayer() {
    const id = newId()
    const gl = glRef.current
    if (gl) F.createTex(gl, id, docSize.current.w, docSize.current.h)
    const newL: LayerStructureItem = {
      id, type: 'raster', name: `Calque ${leaves(layersRef.current).length + 1}`,
      visible: true, locked: false, opacity: 100, fill: 100, blendMode: 'normal',
      x: 0, y: 0, mask: null, effects: [],
    }
    // Insert above the active layer (lands in the same group); else at the top.
    setLayers(prev => pinBackground(insertNode(prev, newL, activeRef.current, false)))
    setActiveId(id)
  }


  /**
   * Adds an adjustment layer above the active one. It carries no pixels - the
   * compositor applies it to everything below, which is what "non-destructive"
   * means here.
   */
  function addAdjustmentLayer(kind: AdjustmentKind) {
    const def = ADJ_BY_KIND[kind]
    if (!def?.implemented) return
    const id = newId()
    const newL: LayerStructureItem = {
      id, type: 'adjustment', name: t(def.labelKey).replace(/\.\.\.$/, ''),
      visible: true, locked: false, opacity: 100, fill: 100, blendMode: 'normal',
      x: 0, y: 0, mask: null, effects: [],
      adjustment: defaultAdjustment(kind),
    }
    setLayers(prev => pinBackground(insertNode(prev, newL, activeRef.current, false)))
    setActiveId(id)
  }


  function deleteLayer(id: string) {
    if (leaves(layersRef.current).length <= 1) return
    const node = findInTree(layersRef.current, id); if (!node) return
    setLayers(prev => {
      const { tree, removed } = removeFromTree(prev, id)
      if (!removed) return prev
      // Free GPU textures for every leaf (and mask) in the removed subtree.
      const gl = glRef.current
      if (gl) [removed, ...allNodes([removed])].forEach(n => {
        const tx = textures.current.get(n.id); if (tx) { gl.deleteTexture(tx); textures.current.delete(n.id) }
        const mx = textures.current.get(F.maskKey(n.id)); if (mx) { gl.deleteTexture(mx); textures.current.delete(F.maskKey(n.id)) }
        pngCache.current.delete(n.id); pngCache.current.delete(F.maskKey(n.id))
      })
      if (activeRef.current === id || !findInTree(tree, activeRef.current ?? '')) setActiveId(leaves(tree)[0]?.id ?? tree[0]?.id ?? null)
      return tree
    })
  }


  function updateLayer(id: string, patch: Partial<LayerStructureItem>) {
    setLayers(prev => mapTree(prev, id, patch))
  }


  // Deep-clone a subtree: fresh ids + cloned colour/mask textures for every leaf.
  function cloneNode(node: LayerStructureItem): LayerStructureItem {
    const gl = glRef.current!
    const { w, h } = docSize.current
    const nid = newId()
    let mask = null as LayerStructureItem['mask']
    if (node.mask?.enabled) {
      F.createTex(gl, F.maskKey(nid), w, h, true)
      const mpx = F.readTex(F.maskKey(node.id)); if (mpx) F.writeTex(F.maskKey(nid), mpx)
      mask = { enabled: true, inverted: node.mask.inverted, layerId: nid }
    }
    if (node.children) return { ...node, id: nid, mask, children: node.children.map(cloneNode) }
    F.createTex(gl, nid, w, h)
    const px = F.readTex(node.id); if (px) F.writeTex(nid, px)
    return { ...node, id: nid, mask }
  }


  // Duplicate a layer/group just above the source, then select the copy.
  function duplicateLayer(id: string) {
    const src = findInTree(layersRef.current, id); if (!src || !glRef.current) return
    const copy = { ...cloneNode(src), name: `${src.name} ${t('layer_copy_suffix')}` }
    setLayers(prev => pinBackground(insertNode(prev, copy, id, false)))
    setActiveId(copy.id)
    F.renderComposite()
  }


  // Wrap a layer/group into a new group, in place.
  function groupLayer(id: string) {
    const node = findInTree(layersRef.current, id); if (!node || node.name === 'Fond') return
    const gid = newId()
    const nGroups = allNodes(layersRef.current).filter(n => n.children).length + 1
    setLayers(prev => {
      const wrap = (nodes: LayerStructureItem[]): LayerStructureItem[] => nodes.map(n => {
        if (n.id === id) return {
          id: gid, type: 'group', name: `${t('layer_group_name')} ${nGroups}`,
          visible: true, locked: false, opacity: 100, fill: 100, blendMode: 'normal',
          mask: null, effects: [], expanded: true, children: [n],
        }
        return n.children ? { ...n, children: wrap(n.children) } : n
      })
      return wrap(prev)
    })
    setActiveId(gid)
  }


  // Dissolve a group: splice its children into its parent, in place.
  function ungroupLayer(id: string) {
    const node = findInTree(layersRef.current, id); if (!node?.children) return
    setLayers(prev => {
      const splice = (nodes: LayerStructureItem[]): LayerStructureItem[] => {
        const out: LayerStructureItem[] = []
        for (const n of nodes) {
          if (n.id === id && n.children) out.push(...n.children)
          else out.push(n.children ? { ...n, children: splice(n.children) } : n)
        }
        return out
      }
      return pinBackground(splice(prev))
    })
    setActiveId(node.children[0]?.id ?? null)
  }


  function toggleClip(id: string) {
    const n = findInTree(layersRef.current, id); if (!n) return
    updateLayer(id, { clipping: !n.clipping })
  }


  function setLayerColor(id: string, colorLabel: string | undefined) {
    updateLayer(id, { colorLabel })
  }


  // Locate a node's parent list + index (render order: 0 = top of that list).
  function locate(tree: LayerStructureItem[], id: string): { list: LayerStructureItem[]; index: number } | null {
    for (let i = 0; i < tree.length; i++) {
      if (tree[i].id === id) return { list: tree, index: i }
      const ch = tree[i].children
      if (ch) { const r = locate(ch, id); if (r) return r }
    }
    return null
  }


  // A layer can merge down when the node directly below it (same list) is also a
  // raster leaf - the result is baked into that lower layer.
  function canMergeDown(id: string): boolean {
    const loc = locate(layersRef.current, id); if (!loc) return false
    const upper = loc.list[loc.index], lower = loc.list[loc.index + 1]
    return !!lower && !upper.children && !lower.children && upper.type === 'raster' && lower.type === 'raster'
  }


  // Read the full visible composite (all layers) back to CPU pixels.
  function readCompositePixels(): Uint8Array | null {
    F.renderComposite()
    const gl = glRef.current, fb = fbPair.current
    if (!gl || !fb) return null
    const { w, h } = docSize.current
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[lastSrc.current].fb)
    const px = new Uint8Array(w * h * 4)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    return px
  }


  // Flatten the whole document to a PNG data URL (used by embedded mode to report
  // the cel back to the host). Same top-to-bottom orientation as texToPng.
  function compositeToPng(): string {
    const px = readCompositePixels()
    const { w, h } = docSize.current
    const c = document.createElement('canvas'); c.width = w; c.height = h
    const ctx = c.getContext('2d'); if (!px || !ctx) return ''
    ctx.putImageData(new ImageData(new Uint8ClampedArray(px), w, h), 0, 0)
    return c.toDataURL('image/png')
  }


  // Composite two stacked raster layers in isolation and return the result pixels.
  function bakePair(lower: LayerStructureItem, upper: LayerStructureItem): Uint8Array | null {
    const gl = glRef.current, pc = progComp.current, vao = quadVAO.current
    const loTex = textures.current.get(lower.id), upTex = textures.current.get(upper.id)
    if (!gl || !pc || !vao || !loTex || !upTex) return null
    const { w, h } = docSize.current
    const A = glFB(gl, w, h), B = glFB(gl, w, h)
    gl.bindVertexArray(vao)
    gl.bindFramebuffer(gl.FRAMEBUFFER, A.fb); gl.viewport(0, 0, w, h)
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT)
    const loMask = lower.mask?.enabled ? (textures.current.get(F.maskKey(lower.id)) ?? null) : null
    const upMask = upper.mask?.enabled ? (textures.current.get(F.maskKey(upper.id)) ?? null) : null
    F.composeLayer(gl, pc, w, h, A.tex, loTex, B.fb, (lower.opacity / 100) * ((lower.fill ?? 100) / 100), BLEND_INT[lower.blendMode] ?? 0, loMask, null)
    F.composeLayer(gl, pc, w, h, B.tex, upTex, A.fb, (upper.opacity / 100) * ((upper.fill ?? 100) / 100), BLEND_INT[upper.blendMode] ?? 0, upMask, upper.clipping ? loTex : null)
    gl.bindFramebuffer(gl.FRAMEBUFFER, A.fb)
    const px = new Uint8Array(w * h * 4)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.bindVertexArray(null)
    gl.deleteFramebuffer(A.fb); gl.deleteTexture(A.tex); gl.deleteFramebuffer(B.fb); gl.deleteTexture(B.tex)
    return px
  }


  // Merge a layer into the raster layer directly below it (bakes blend/opacity/mask
  // of both). The result keeps the lower layer's id/name/position, reset to normal.
  function mergeDown(id: string) {
    const gl = glRef.current
    if (!gl || !canMergeDown(id)) return
    const loc = locate(layersRef.current, id)!
    const upper = loc.list[loc.index], lower = loc.list[loc.index + 1]
    const px = bakePair(lower, upper); if (!px) return
    // Drop the upper layer's textures and the lower layer's (now-baked) mask.
    const freeTex = (k: string) => { const x = textures.current.get(k); if (x) { gl.deleteTexture(x); textures.current.delete(k) }; pngCache.current.delete(k) }
    freeTex(upper.id); freeTex(F.maskKey(upper.id)); freeTex(F.maskKey(lower.id))
    setLayers(prev => {
      let tree = mapTree(prev, lower.id, { blendMode: 'normal', opacity: 100, fill: 100, mask: null, clipping: false })
      tree = removeFromTree(tree, upper.id).tree
      return pinBackground(tree)
    })
    setActiveId(lower.id)
    F.writeTex(lower.id, px)   // upload baked pixels + recomposite
  }


  // Flatten everything into a single opaque background layer.
  function flattenImage() {
    const gl = glRef.current; if (!gl) return
    if (allNodes(layersRef.current).length <= 1) return
    const px = readCompositePixels(); if (!px) return
    const { w, h } = docSize.current
    const id = newId(); F.createTex(gl, id, w, h)
    allNodes(layersRef.current).forEach(n => {
      const tx = textures.current.get(n.id); if (tx) { gl.deleteTexture(tx); textures.current.delete(n.id) }
      const mx = textures.current.get(F.maskKey(n.id)); if (mx) { gl.deleteTexture(mx); textures.current.delete(F.maskKey(n.id)) }
    })
    const flat: LayerStructureItem = {
      id, type: 'raster', name: 'Fond', visible: true, locked: false,
      opacity: 100, fill: 100, blendMode: 'normal', x: 0, y: 0, mask: null, effects: [],
    }
    setLayers([flat]); setActiveId(id)
    F.writeTex(id, px)
  }


  // ── Document-wide transforms (crop · rotate · flip) ─────────────────────────
  function transformDocument(op: DocOp) {
    const gl = glRef.current; if (!gl) return
    const { w: oldW, h: oldH } = docSize.current
    let newW = oldW, newH = oldH
    if (op.kind === 'crop') { newW = Math.max(1, Math.round(op.rect.w)); newH = Math.max(1, Math.round(op.rect.h)) }
    else if (op.kind === 'rot90cw' || op.kind === 'rot90ccw') { newW = oldH; newH = oldW }
    // Dimension changes are meaningless in embedded mode (the host expects the
    // cel size it asked for).
    if (embedded && (newW !== oldW || newH !== oldH)) return

    // 0. Snapshot the whole document BEFORE anything changes. This is what makes
    //    crop / rotate / flip undoable: pixel entries are expressed in the old
    //    geometry, so restoring that geometry is a prerequisite for replaying
    //    them - which is why the stack no longer has to be discarded.
    const beforeState = F.captureDocState()

    // 1. Read every texture (layer colours AND masks) and transform it on CPU.
    const src = document.createElement('canvas'); src.width = oldW; src.height = oldH
    const sctx = src.getContext('2d', { willReadFrequently: true })!
    const dst = document.createElement('canvas'); dst.width = newW; dst.height = newH
    const dctx = dst.getContext('2d', { willReadFrequently: true })!
    const entries: { id: string; px: Uint8Array }[] = []
    for (const id of [...textures.current.keys()]) {
      const px = F.readTex(id); if (!px) continue
      sctx.clearRect(0, 0, oldW, oldH)
      sctx.putImageData(new ImageData(new Uint8ClampedArray(px), oldW, oldH), 0, 0)
      dctx.save()
      dctx.clearRect(0, 0, newW, newH)
      switch (op.kind) {
        case 'crop':     dctx.translate(-Math.round(op.rect.x), -Math.round(op.rect.y)); break
        case 'rot90cw':  dctx.translate(newW, 0); dctx.rotate(Math.PI / 2); break
        case 'rot90ccw': dctx.translate(0, newH); dctx.rotate(-Math.PI / 2); break
        case 'rot180':   dctx.translate(newW, newH); dctx.rotate(Math.PI); break
        case 'flipH':    dctx.translate(newW, 0); dctx.scale(-1, 1); break
        case 'flipV':    dctx.translate(0, newH); dctx.scale(1, -1); break
      }
      dctx.drawImage(src, 0, 0)
      dctx.restore()
      entries.push({ id, px: new Uint8Array(dctx.getImageData(0, 0, newW, newH).data.buffer) })
    }

    // 2. Abort anything that references the old geometry.
    if (xfActive.current) { xfActive.current = false; xfSnap.current = null; xfDrag.current = null }
    setTextEdit(null); setTextValue('')
    adjBaseRef.current = null; filtBaseRef.current = null
    setAdjust(ADJUST_ZERO); setAdjInvert(false); setAdjGray(false); setFilter(FILTER_ZERO)
    F.clearBrushStroke(); F.clearMaskStroke()
    selMask.current = null; lastSelMask.current = null; selCanvas.current = null; selPathRef.current = null
    setHasSel(false); setSelection(null); setCropRect(null)
    clipboardRef.current = null
    F.pushUndoEntry(beforeState)
    pngCache.current.clear()

    // 3. Swap in the new geometry and rebuild every GPU resource at the new size.
    docSize.current = { w: newW, h: newH }
    setDocDims({ w: newW, h: newH })
    for (const { id, px } of entries) {
      const old = textures.current.get(id)
      if (old) gl.deleteTexture(old)
      textures.current.delete(id)
      F.createTex(gl, id, newW, newH)
      gl.bindTexture(gl.TEXTURE_2D, textures.current.get(id)!)
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, newW, newH, gl.RGBA, gl.UNSIGNED_BYTE, px)
      texVersion.current.set(id, (texVersion.current.get(id) ?? 0) + 1)
    }
    fbPair.current = [glFB(gl, newW, newH), glFB(gl, newW, newH)]
    fbPoolAll.current.forEach(f => { gl.deleteFramebuffer(f.fb); gl.deleteTexture(f.tex) })
    fbPoolAll.current = []; fbPoolFree.current = []
    if (strokeTexRef.current) { gl.deleteTexture(strokeTexRef.current); strokeTexRef.current = null }
    if (strokeCanvasRef.current) { strokeCanvasRef.current.width = newW; strokeCanvasRef.current.height = newH }

    F.renderComposite()
    setThumbNonce(v => v + 1)
    F.fitToScreen()

    // 4. Persist: new dims on the document row + the transformed pixels.
    if (!embedded && docId) {
      if (newW !== oldW || newH !== oldH) layerApi.updateDoc(docId, { width: newW, height: newH }).catch(() => {})
      saveMut.mutate(F.buildSaveStructure())
    }
  }


  // Apply the pending crop-tool rectangle.
  function applyCrop() {
    const r = cropRectRef.current
    if (!r || r.w < 1 || r.h < 1) { setCropRect(null); return }
    const { w, h } = docSize.current
    setCropRect(null)
    // Full-document rect → nothing to do.
    if (Math.round(r.x) === 0 && Math.round(r.y) === 0 && Math.round(r.w) === w && Math.round(r.h) === h) return
    transformDocument({ kind: 'crop', rect: r })
  }


  // Crop the document to the active selection's bounding box.
  function cropToSelection() {
    const m = selMask.current; if (!m) return
    const { w, h } = docSize.current
    let x0 = w, y0 = h, x1 = -1, y1 = -1
    for (let p = 0; p < m.length; p++) {
      if (m[p] < 128) continue
      const x = p % w, y = (p / w) | 0
      if (x < x0) x0 = x; if (x > x1) x1 = x
      if (y < y0) y0 = y; if (y > y1) y1 = y
    }
    if (x1 < x0 || y1 < y0) return
    transformDocument({ kind: 'crop', rect: { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 } })
  }


  // ── Active-layer transforms (flip / rotate in place, undoable) ──────────────
  function transformLayer(kind: 'flipH' | 'flipV' | 'rot180') {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked || layer.children) return
    const px = F.readTex(id); if (!px) return
    const { w, h } = docSize.current
    F.pushUndo(id)
    const src = document.createElement('canvas'); src.width = w; src.height = h
    src.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(px), w, h), 0, 0)
    const dst = document.createElement('canvas'); dst.width = w; dst.height = h
    const ctx = dst.getContext('2d', { willReadFrequently: true })!
    if (kind === 'flipH')      { ctx.translate(w, 0); ctx.scale(-1, 1) }
    else if (kind === 'flipV') { ctx.translate(0, h); ctx.scale(1, -1) }
    else                       { ctx.translate(w, h); ctx.rotate(Math.PI) }
    ctx.drawImage(src, 0, 0)
    F.writeTex(id, new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer))
  }


  // Arrow-key nudge: shift the active layer's pixels. A burst of presses within
  // 800 ms shares a single undo entry.
  function nudgeLayer(dx: number, dy: number) {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked || layer.lockPosition || layer.children) return
    const px = F.readTex(id); if (!px) return
    if (!nudgeTimer.current) F.pushUndo(id)
    else clearTimeout(nudgeTimer.current)
    nudgeTimer.current = setTimeout(() => { nudgeTimer.current = null }, 800)
    const { w, h } = docSize.current
    const src = document.createElement('canvas'); src.width = w; src.height = h
    src.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(px), w, h), 0, 0)
    const dst = document.createElement('canvas'); dst.width = w; dst.height = h
    const ctx = dst.getContext('2d', { willReadFrequently: true })!
    ctx.drawImage(src, dx, dy)
    F.writeTex(id, new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer))
  }


  // ── Clipboard (internal): copy / cut / paste-as-new-layer ───────────────────
  function copySelection(cut: boolean) {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.children) return
    const px = F.readTex(id); if (!px) return
    const { w, h } = docSize.current
    const sel = selMask.current
    const out = new Uint8Array(px.length)
    if (sel) {
      for (let p = 0; p < w * h; p++) {
        const cov = sel[p] / 255
        if (cov <= 0) continue
        const i = p * 4
        out[i] = px[i]; out[i+1] = px[i+1]; out[i+2] = px[i+2]
        out[i+3] = Math.round(px[i+3] * cov)
      }
    } else out.set(px)
    clipboardRef.current = { w, h, px: out }
    if (cut && !layer.locked) {
      F.pushUndo(id)
      if (sel) {
        for (let p = 0; p < w * h; p++) {
          const cov = sel[p] / 255
          if (cov > 0) px[p*4+3] = Math.round(px[p*4+3] * (1 - cov))
        }
        F.writeTex(id, px)
      } else {
        F.writeTex(id, new Uint8Array(px.length))
      }
    }
  }


  function pasteAsLayer(name?: string) {
    const clip = clipboardRef.current
    const gl = glRef.current
    if (!clip || !gl) return
    const { w, h } = docSize.current
    let px: Uint8Array
    if (clip.w !== w || clip.h !== h) {
      // Geometry changed since copy → centre the clip content on a doc-size canvas.
      const tmp = document.createElement('canvas'); tmp.width = clip.w; tmp.height = clip.h
      tmp.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(clip.px), clip.w, clip.h), 0, 0)
      const c = document.createElement('canvas'); c.width = w; c.height = h
      const ctx = c.getContext('2d')!
      ctx.drawImage(tmp, Math.round((w - clip.w) / 2), Math.round((h - clip.h) / 2))
      px = new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer)
    } else {
      px = new Uint8Array(clip.px)   // pastes stay independent
    }
    const nid = newId()
    F.createTex(gl, nid, w, h)
    const newL: LayerStructureItem = {
      id: nid, type: 'raster', name: name ?? t('layer_paste_layer_name'),
      visible: true, locked: false, opacity: 100, fill: 100, blendMode: 'normal',
      x: 0, y: 0, mask: null, effects: [],
    }
    setLayers(prev => pinBackground(insertNode(prev, newL, activeRef.current, false)))
    setActiveId(nid)
    F.writeTex(nid, px)
  }


  // Ctrl+J - duplicate the layer, or "layer via copy" when a selection is active.
  function layerViaCopy() {
    if (selMask.current) {
      const keep = clipboardRef.current          // don't clobber the user's clipboard
      copySelection(false)
      pasteAsLayer(t('layer_via_copy_name'))
      clipboardRef.current = keep
    } else if (activeRef.current) {
      duplicateLayer(activeRef.current)
    }
  }


  // ── Import an image file as a new layer (File menu · drag-and-drop) ─────────
  function importImageAsLayer(file: File) {
    if (!file.type.startsWith('image/')) return
    const url = URL.createObjectURL(file)
    const img = new Image()
    img.onload = () => {
      URL.revokeObjectURL(url)
      const gl = glRef.current; if (!gl) return
      const { w, h } = docSize.current
      const c = document.createElement('canvas'); c.width = w; c.height = h
      const ctx = c.getContext('2d')!
      // 100% scale, centred; fitted down only when larger than the document.
      const s = Math.min(1, w / img.width, h / img.height)
      const dw = img.width * s, dh = img.height * s
      ctx.drawImage(img, (w - dw) / 2, (h - dh) / 2, dw, dh)
      const nid = newId()
      F.createTex(gl, nid, w, h)
      const newL: LayerStructureItem = {
        id: nid, type: 'raster', name: file.name.replace(/\.[^.]+$/, '') || 'Image',
        visible: true, locked: false, opacity: 100, fill: 100, blendMode: 'normal',
        x: 0, y: 0, mask: null, effects: [],
      }
      setLayers(prev => pinBackground(insertNode(prev, newL, activeRef.current, false)))
      setActiveId(nid)
      F.writeTex(nid, new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer))
    }
    img.onerror = () => URL.revokeObjectURL(url)
    img.src = url
  }

  /** "Import image as layer": the image comes from the core picker. */
  async function importImageFromPicker() {
    const file = await pickImageFile({ title: t('layer_import_image') })
    if (file) importImageAsLayer(file)
  }

  function soloLayer(id: string) {
    setLayers(prev => {
      const restore = (list: LayerStructureItem[], mem: Map<string, boolean>): LayerStructureItem[] =>
        list.map(n => n.children
          ? { ...n, visible: mem.get(n.id) ?? n.visible, children: restore(n.children, mem) }
          : { ...n, visible: mem.get(n.id) ?? n.visible })
      if (soloMemory.current && soloMemory.current.id === id) {
        const mem = soloMemory.current.map; soloMemory.current = null
        return restore(prev, mem)
      }
      // (re)isolate - snapshot original visibility only on the first solo.
      const map = soloMemory.current?.map ?? (() => { const m = new Map<string, boolean>(); allNodes(prev).forEach(n => m.set(n.id, n.visible)); return m })()
      const keep = new Set<string>()
      const findPath = (list: LayerStructureItem[], anc: string[]): boolean => {
        for (const n of list) {
          if (n.id === id) { anc.forEach(a => keep.add(a)); keep.add(n.id); return true }
          if (n.children && findPath(n.children, [...anc, n.id])) return true
        }
        return false
      }
      findPath(prev, [])
      soloMemory.current = { map, id }
      const apply = (list: LayerStructureItem[]): LayerStructureItem[] =>
        list.map(n => n.children
          ? { ...n, visible: keep.has(n.id), children: apply(n.children) }
          : { ...n, visible: keep.has(n.id) })
      return apply(prev)
    })
  }


  // Reorder: move `dragId` relative to `targetId` (sibling before/after, or into a
  // group). Blocks dropping a group into its own descendant; keeps "Fond" pinned.
  function reorderLayers(dragId: string, targetId: string, after: boolean, intoGroup = false) {
    if (dragId === targetId) return
    if (isDescendant(layersRef.current, dragId, targetId)) return
    setLayers(prev => {
      const { tree, removed } = removeFromTree(prev, dragId)
      if (!removed || removed.name === 'Fond') return prev
      return pinBackground(insertNode(tree, removed, targetId, after, intoGroup))
    })
    F.renderComposite()
  }


  // Paint a layer's real pixels (downscaled, over a transparency checkerboard)
  // into a small canvas for the Layers-panel thumbnail.
  function paintLayerThumb(canvas: HTMLCanvasElement, id: string) {
    const ctx = canvas.getContext('2d'); if (!ctx) return
    const cw = canvas.width, ch = canvas.height
    // Checkerboard background (transparency).
    const sq = 5
    for (let y = 0; y < ch; y += sq) for (let x = 0; x < cw; x += sq) {
      ctx.fillStyle = ((x / sq + y / sq) & 1) ? '#3a3a3a' : '#5a5a5a'
      ctx.fillRect(x, y, sq, sq)
    }
    const px = F.readTex(id); if (!px) return
    const { w, h } = docSize.current
    const tmp = document.createElement('canvas'); tmp.width = w; tmp.height = h
    tmp.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(px), w, h), 0, 0)
    const s = Math.min(cw / w, ch / h)
    const dw = w * s, dh = h * s, dx = (cw - dw) / 2, dy = (ch - dh) / 2
    ctx.imageSmoothingEnabled = true
    ctx.drawImage(tmp, dx, dy, dw, dh)
  }


  // ── Layer masks ─────────────────────────────────────────────────────────────
  function addMask(id: string) {
    const gl = glRef.current; if (!gl) return
    const { w, h } = docSize.current
    if (!textures.current.has(F.maskKey(id))) F.createTex(gl, F.maskKey(id), w, h, true) // all white = visible
    updateLayer(id, { mask: { enabled: true, inverted: false, layerId: id } })
    setEditingMask(true)
    F.renderComposite()
  }

  function removeMask(id: string) {
    const gl = glRef.current
    const tex = textures.current.get(F.maskKey(id))
    if (gl && tex) { gl.deleteTexture(tex); textures.current.delete(F.maskKey(id)) }
    updateLayer(id, { mask: null })
    if (activeRef.current === id) setEditingMask(false)
    F.renderComposite()
  }


  // ── Brush preset selection ────────────────────────────────────────────────
  function selectBrush(id: string) {
    const preset = BRUSH_PRESETS.find(b => b.id === id)
    if (!preset) return
    setBrushPreset(id)
    setTool('brush')
    // Preset supplies the "character"; we also seed hardness, flow and the full
    // dynamics from the preset, and the suggested size *only* if the user hasn't
    // manually tuned it. The Studio can then tweak any of these live.
    setBrushHard(preset.hardness)
    setBrushFlow(Math.round(preset.flow * 100))
    setBrushDyn(extractDyn(preset))
    if (!sizeTouched.current) setBrushSize(preset.defaultSize)
  }


  // Size setter that records a manual user override.
  function handleSetBrushSize(v: number) {
    sizeTouched.current = true
    setBrushSize(v)
  }

  return { pinBackground, addLayer, addAdjustmentLayer, deleteLayer, updateLayer, cloneNode, duplicateLayer, groupLayer, ungroupLayer, toggleClip, setLayerColor, locate, canMergeDown, readCompositePixels, compositeToPng, bakePair, mergeDown, flattenImage, transformDocument, applyCrop, cropToSelection, transformLayer, nudgeLayer, copySelection, pasteAsLayer, layerViaCopy, importImageAsLayer, importImageFromPicker, soloLayer, reorderLayers, paintLayerThumb, addMask, removeMask, selectBrush, handleSetBrushSize }
}
