import { Copy } from 'lucide-react'
import { type LayerStructureItem } from '../../api'
import { BLEND_INT } from '../model/blend'
import { leaves, allNodes } from '../model/tree'
import { VERT_COMP } from '../renderer/shaders'
import { uloc, glFB } from '../renderer/glUtils'
import { ADJ_BY_KIND, readAdjustment } from '../model/adjustmentLayers'
import type { EditorState, EditorApi } from './context'

export function makeGlCore(S: EditorState, F: EditorApi) {
  const { canvasRef, compositeScissor, compositeVersion, displayRaf, docSize, fbPair, fbPoolAll, fbPoolFree, glRef, lastSrc, layersRef, maskStroke, mipBuiltAt, mipSrc, mipVersion, pngCache, progAdj, progComp, progDisp, quadVAO, rotRef, setThumbNonce, strokePreviewRef, strokeTexRef, texEnsuredRef, texVersion, textures, viewSizeRef, vsRef } = S

  // ── WebGL helpers ─────────────────────────────────────────────────────────
  function createTex(gl: WebGL2RenderingContext, id: string, w: number, h: number, white = false) {
    const tex = gl.createTexture()!
    gl.bindTexture(gl.TEXTURE_2D, tex)
    const px = new Uint8Array(w * h * 4)
    if (white) { for (let i = 0; i < px.length; i += 4) { px[i]=255; px[i+1]=255; px[i+2]=255; px[i+3]=255 } }
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
    textures.current.set(id, tex)
  }


  function ensureTex(gl: WebGL2RenderingContext) {
    const { w, h } = docSize.current
    // Walk the whole tree: raster leaves get a colour texture; any node with a
    // mask gets a mask texture.
    allNodes(layersRef.current).forEach(l => {
      if (!l.children && l.type === 'raster' && !textures.current.has(l.id)) {
        createTex(gl, l.id, w, h, l.name === 'Fond')
      }
      if (l.mask?.enabled && !textures.current.has(maskKey(l.id))) {
        createTex(gl, maskKey(l.id), w, h, true) // white = fully visible
      }
    })
  }


  function readTex(id: string): Uint8Array | null {
    const gl = glRef.current
    const tex = textures.current.get(id)
    if (!gl || !tex) return null
    const { w, h } = docSize.current
    const fb = gl.createFramebuffer()!
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
    const px = new Uint8Array(w * h * 4)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.deleteFramebuffer(fb)
    return px
  }


  function writeTex(id: string, px: Uint8Array) {
    const gl = glRef.current
    const tex = textures.current.get(id)
    if (!gl || !tex) return
    const { w, h } = docSize.current
    gl.bindTexture(gl.TEXTURE_2D, tex)
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    texVersion.current.set(id, (texVersion.current.get(id) ?? 0) + 1)
    renderComposite()
    setThumbNonce(v => v + 1)   // discrete edit → refresh thumbnails
  }


  // Sub-rectangle texture read/write - the workhorses of dirty-rect undo. A brush
  // stroke's history entry is only as big as the stroke, not the document.
  function readTexRect(id: string, x: number, y: number, w: number, h: number): Uint8Array | null {
    const gl = glRef.current
    const tex = textures.current.get(id)
    if (!gl || !tex || w <= 0 || h <= 0) return null
    const fb = gl.createFramebuffer()!
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
    const px = new Uint8Array(w * h * 4)
    gl.readPixels(x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.deleteFramebuffer(fb)
    return px
  }


  function writeTexRect(id: string, x: number, y: number, w: number, h: number, px: Uint8Array) {
    const gl = glRef.current
    const tex = textures.current.get(id)
    if (!gl || !tex || w <= 0 || h <= 0) return
    gl.bindTexture(gl.TEXTURE_2D, tex)
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px)
    texVersion.current.set(id, (texVersion.current.get(id) ?? 0) + 1)
    renderComposite()
    setThumbNonce(v => v + 1)
  }


  // Copy a sub-rectangle out of a full-layer pixel buffer.
  function cropPixels(src: Uint8Array, docW: number, x: number, y: number, w: number, h: number): Uint8Array {
    const out = new Uint8Array(w * h * 4)
    for (let row = 0; row < h; row++) {
      const so = ((y + row) * docW + x) * 4
      out.set(src.subarray(so, so + w * 4), row * w * 4)
    }
    return out
  }


  // ── Pixel persistence (.kblay) ──────────────────────────────────────────
  // A raster layer's pixels are serialised to PNG (data URL) and stored in
  // `layers_structure`. Reads and writes go through read/writeTex; serialisation
  // is symmetric, so the round-trip is exact (the internal PNG may be flipped
  // vertically - harmless, since save and load share the same path).
  function texToPng(id: string): string | undefined {
    // Version-keyed cache: autosave serialises the whole tree, but only layers
    // whose pixels changed since the previous save pay the PNG encode again.
    const v = texVersion.current.get(id) ?? 0
    const hit = pngCache.current.get(id)
    if (hit && hit.v === v) return hit.png
    const px = readTex(id)
    if (!px) return undefined
    const { w, h } = docSize.current
    const c = document.createElement('canvas'); c.width = w; c.height = h
    const ctx = c.getContext('2d'); if (!ctx) return undefined
    ctx.putImageData(new ImageData(new Uint8ClampedArray(px), w, h), 0, 0)
    const png = c.toDataURL('image/png')
    pngCache.current.set(id, { v, png })
    return png
  }


  // `at` carries the layer's own origin when the PNG holds only its tight
  // rectangle - that is how importers (PSD, XCF…) avoid storing one
  // document-sized bitmap per layer. Legacy documents have no origin and their
  // PNG *is* document-sized, so they keep the historical stretch-to-fit path:
  // that also absorbs a document resized after the pixels were written.
  function loadPngToTex(id: string, dataUrl: string, at?: { x: number; y: number }) {
    const img = new Image()
    img.onload = () => {
      const { w, h } = docSize.current
      const c = document.createElement('canvas'); c.width = w; c.height = h
      const ctx = c.getContext('2d'); if (!ctx) return
      if (at) ctx.drawImage(img, at.x, at.y)   // tight rect, natural size
      else    ctx.drawImage(img, 0, 0, w, h)   // legacy: full-document bitmap
      writeTex(id, new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer))
    }
    img.src = dataUrl
  }


  // Build the structure to persist, injecting the current pixels into it.
  function buildSaveStructure(): LayerStructureItem[] {
    const walk = (nodes: LayerStructureItem[]): LayerStructureItem[] => nodes.map(n => {
      const copy: LayerStructureItem = { ...n }
      if (n.children) {
        copy.children = walk(n.children)
      } else if (n.type === 'raster') {
        copy.data = texToPng(n.id)
      }
      if (n.mask?.enabled) {
        const md = texToPng(maskKey(n.id)); if (md) copy.mask_data = md
      }
      return copy
    })
    return walk(layersRef.current)
  }


  function composeLayer(
    gl: WebGL2RenderingContext, pc: WebGLProgram, w: number, h: number,
    srcTex: WebGLTexture, layerTex: WebGLTexture, dstFb: WebGLFramebuffer,
    opacity: number, mode: number, maskTex?: WebGLTexture | null, clipTex?: WebGLTexture | null,
  ) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, dstFb)
    gl.viewport(0, 0, w, h)
    gl.useProgram(pc)
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, srcTex)
    gl.uniform1i(uloc(gl, pc, 'uBase'), 0)
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, layerTex)
    gl.uniform1i(uloc(gl, pc, 'uLayer'), 1)
    gl.uniform1f(uloc(gl, pc, 'uOpacity'), opacity)
    gl.uniform1i(uloc(gl, pc, 'uMode'), mode)
    if (maskTex) {
      gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, maskTex)
      gl.uniform1i(uloc(gl, pc, 'uMask'), 2)
      gl.uniform1i(uloc(gl, pc, 'uHasMask'), 1)
    } else {
      gl.uniform1i(uloc(gl, pc, 'uHasMask'), 0)
    }
    if (clipTex) {
      gl.activeTexture(gl.TEXTURE3); gl.bindTexture(gl.TEXTURE_2D, clipTex)
      gl.uniform1i(uloc(gl, pc, 'uClip'), 3)
      gl.uniform1i(uloc(gl, pc, 'uHasClip'), 1)
    } else {
      gl.uniform1i(uloc(gl, pc, 'uHasClip'), 0)
    }
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
  }

  const maskKey = (id: string) => `${id}::mask`


  // Display-only pass: re-blit the already-composited document with the current
  // pan / zoom / rotation. This is the ONLY work that has to run when just the
  // view moves - the (potentially expensive) layer-tree compositing done by
  // renderComposite() is skipped entirely, which keeps panning and zooming smooth
  // even on documents with many layers or groups.
  function renderDisplay() {
    const gl  = glRef.current
    const pd  = progDisp.current
    const vao = quadVAO.current
    const fb  = fbPair.current
    const cv  = canvasRef.current
    if (!gl || !pd || !vao || !fb || !cv) return

    const { w, h } = docSize.current
    const dpr = window.devicePixelRatio || 1

    // Only resize canvas when its actual pixel size changes (resizing resets WebGL state)
    const newW = Math.round(cv.clientWidth  * dpr)
    const newH = Math.round(cv.clientHeight * dpr)
    viewSizeRef.current = { w: cv.clientWidth, h: cv.clientHeight }
    if (cv.width !== newW || cv.height !== newH) { cv.width = newW; cv.height = newH }

    const src = lastSrc.current
    const vs = vsRef.current
    gl.bindVertexArray(vao)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, newW, newH)
    gl.clearColor(0.1, 0.1, 0.1, 1)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.useProgram(pd)
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, fb[src].tex)
    // The display shader only reads the mip chain below 25% zoom (above that it
    // supersamples LOD 0), so mips are rebuilt lazily: only when the view is that
    // far out AND the composite changed since the last rebuild - and while a
    // stroke is in progress at most every 150 ms (a full-doc generateMipmap per
    // brush-dab frame was the single biggest paint-time cost on large documents).
    if (vs.zoom * dpr < 0.25) {
      const stale = mipVersion.current !== compositeVersion.current || mipSrc.current !== src
      const painting = strokePreviewRef.current !== null || maskStroke.current !== null
      const now = performance.now()
      if (stale && (!painting || now - mipBuiltAt.current > 150)) {
        gl.generateMipmap(gl.TEXTURE_2D)
        mipVersion.current = compositeVersion.current
        mipSrc.current = src
        mipBuiltAt.current = now
      }
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    } else {
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
    }
    gl.uniform1i(uloc(gl, pd, 'uTex'), 0)
    gl.uniform2f(uloc(gl, pd, 'uOffset'), vs.panX * dpr, vs.panY * dpr)
    gl.uniform2f(uloc(gl, pd, 'uScale'),  w * vs.zoom * dpr, h * vs.zoom * dpr)
    gl.uniform2f(uloc(gl, pd, 'uViewport'), newW, newH)
    gl.uniform1f(uloc(gl, pd, 'uRot'), rotRef.current)
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
    gl.bindVertexArray(null)
  }


  // Coalesce view-only redraws (pan/zoom/rotate) to one per animation frame: a
  // high-refresh stylus or mouse can emit several pointermove events per frame,
  // each committing a new viewState - without this each would blit the document
  // and repaint the overlay again for the same frame.
  function scheduleDisplay() {
    if (displayRaf.current != null) return
    displayRaf.current = requestAnimationFrame(() => {
      displayRaf.current = null
      renderDisplay()
      F.redrawOverlay()
    })
  }


  function renderComposite() {
    const gl  = glRef.current
    const pc  = progComp.current
    const vao = quadVAO.current
    const fb  = fbPair.current
    const cv  = canvasRef.current
    if (!gl || !pc || !vao || !fb || !cv) return

    // Texture allocation only has to happen when the layer *structure* changes.
    // Immutable layer updates hand us a fresh array reference, so a cheap identity
    // check skips the whole-tree walk on every stroke-flush / view composite.
    if (texEnsuredRef.current !== layersRef.current) {
      ensureTex(gl)
      texEnsuredRef.current = layersRef.current
    }

    const { w, h } = docSize.current

    gl.bindVertexArray(vao)

    // Dirty-rect compositing: while a stroke is in progress, every pass (clears
    // included) is scissored to the region stamped this frame. Outside that
    // rectangle each ping-pong attachment still holds the previous frame's value
    // for the same pass - valid because the pass chain is identical across the
    // stroke - so per-frame cost is O(brush area) instead of O(document area).
    const sc = compositeScissor.current
    if (sc) {
      const sx = Math.max(0, Math.floor(sc.x0)), sy = Math.max(0, Math.floor(sc.y0))
      const sw = Math.min(w, Math.ceil(sc.x1)) - sx, sh = Math.min(h, Math.ceil(sc.y1)) - sy
      if (sw > 0 && sh > 0) {
        gl.enable(gl.SCISSOR_TEST)
        gl.scissor(sx, sy, sw, sh)   // FB row 0 = doc top row (VERT_COMP convention)
      }
    }

    // Clear the accumulator fb
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[0].fb)
    gl.viewport(0, 0, w, h)
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT)
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[1].fb)
    gl.clear(gl.COLOR_BUFFER_BIT)

    const strokePrev = strokePreviewRef.current
    // Pool helpers for isolated group compositing (doc-size FB pairs, reused).
    const acquireFB = () => fbPoolFree.current.pop() ?? (() => { const n = glFB(gl, w, h); fbPoolAll.current.push(n); return n })()
    const releaseFB = (f: ReturnType<typeof glFB>) => fbPoolFree.current.push(f)
    const clearFB = (f: ReturnType<typeof glFB>) => {
      gl.bindFramebuffer(gl.FRAMEBUFFER, f.fb); gl.viewport(0, 0, w, h)
      gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT)
    }

    // Recursively composite a sibling list (top-to-bottom array) onto pair P at
    // index `src` (the backdrop). Groups are flattened in isolation onto a pooled
    // pair, then blended back with the group's opacity·fill/blend/mask. Returns
    // the pair index now holding the result.
    const compositeInto = (P: ReturnType<typeof glFB>[], nodes: LayerStructureItem[], src: number): number => {
      let dst = src ^ 1
      let clipBase: WebGLTexture | null = null   // alpha source for clipped layers above
      for (let i = nodes.length - 1; i >= 0; i--) {   // bottom → top
        const node = nodes[i]
        if (!node.visible) { if (!node.clipping) clipBase = null; continue }
        const eff = (node.opacity / 100) * ((node.fill ?? 100) / 100)
        const mode = BLEND_INT[node.blendMode] ?? 0
        const mTex = node.mask?.enabled ? (textures.current.get(maskKey(node.id)) ?? null) : null
        const clipTex = node.clipping ? clipBase : null
        if (node.children) {                            // group → isolate then blend
          const A = acquireFB(), B = acquireFB(); clearFB(A); clearFB(B)
          const gp = [A, B]
          const gsrc = compositeInto(gp, node.children, 0)
          composeLayer(gl, pc, w, h, P[src].tex, gp[gsrc].tex, P[dst].fb, eff, mode, mTex, clipTex)
          ;[src, dst] = [dst, src]
          releaseFB(A); releaseFB(B)
          clipBase = null
        } else if (node.type === 'raster') {
          const layerTex = textures.current.get(node.id)
          if (layerTex) {
            composeLayer(gl, pc, w, h, P[src].tex, layerTex, P[dst].fb, eff, mode, mTex, clipTex)
            ;[src, dst] = [dst, src]
            // Live stroke preview directly above the active layer (clipped alike).
            if (strokePrev && node.id === strokePrev.layerId && strokeTexRef.current) {
              composeLayer(gl, pc, w, h, P[src].tex, strokeTexRef.current, P[dst].fb, 1.0, strokePrev.isErase ? 10 : 0, null, clipTex)
              ;[src, dst] = [dst, src]
            }
          }
          if (!node.clipping) clipBase = layerTex ?? null
        } else if (node.type === 'adjustment') {
          // Non-destructive: transform everything composited so far, leaving the
          // layers underneath untouched.
          const adj = readAdjustment(node.adjustment)
          const def = adj ? ADJ_BY_KIND[adj.kind] : null
          const pa = progAdj.current
          if (adj && def && def.uKind > 0 && pa && eff > 0.001) {
            gl.useProgram(pa)
            gl.bindFramebuffer(gl.FRAMEBUFFER, P[dst].fb)
            gl.viewport(0, 0, w, h)
            gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, P[src].tex)
            gl.uniform1i(uloc(gl, pa, 'uTex'), 0)
            gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, mTex ?? P[src].tex)
            gl.uniform1i(uloc(gl, pa, 'uMask'), 1)
            gl.uniform1i(uloc(gl, pa, 'uHasMask'), mTex ? 1 : 0)
            gl.uniform1i(uloc(gl, pa, 'uKind'), def.uKind)
            gl.uniform1f(uloc(gl, pa, 'uOpacity'), eff)
            gl.uniform4f(uloc(gl, pa, 'uP'), adj.p[0], adj.p[1], adj.p[2], adj.p[3])
            gl.uniform3f(uloc(gl, pa, 'uColor'), adj.color[0], adj.color[1], adj.color[2])
            gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
            ;[src, dst] = [dst, src]
            gl.useProgram(pc)
          }
          if (!node.clipping) clipBase = null
        } else if (!node.clipping) {
          clipBase = null   // text leaves are not composited yet
        }
      }
      return src
    }

    const src = compositeInto(fb, layersRef.current, 0)
    lastSrc.current = src
    gl.disable(gl.SCISSOR_TEST)
    gl.bindVertexArray(null)
    compositeVersion.current++

    // Push the freshly composited result to the screen.
    renderDisplay()
  }

  return { createTex, ensureTex, readTex, writeTex, readTexRect, writeTexRect, cropPixels, texToPng, loadPngToTex, buildSaveStructure, composeLayer, maskKey, renderDisplay, scheduleDisplay, renderComposite }
}
