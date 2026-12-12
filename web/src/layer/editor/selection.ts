import { Crop } from 'lucide-react'
import { hexToRgb } from '../../ui'
import { findInTree } from '../model/tree'
import { maskBlur, maskMorph } from '../select/maskOps'
import { buildSelOutline } from '../select/outline'
import type { EditorState, EditorApi } from './context'

export function makeSelection(S: EditorState, F: EditorApi) {
  const { activeRef, antsPhase, boRef, cropRectRef, docSize, fgRef, lastSelMask, layersRef, pixelGridRef, rotRef, selCanvas, selMask, selModeRef, selPathRef, setHasSel, setSelection, toolRef, viewSizeRef, vsRef, wandContigRef, wandTolRef } = S

  // ── Flood fill ────────────────────────────────────────────────────────────
  function floodFill(cx: number, cy: number) {
    const id = activeRef.current
    if (!id) return
    const px = F.readTex(id)
    if (!px) return
    F.pushUndo()

    const { w, h } = docSize.current
    const [sx, sy] = F.screenToDoc(cx, cy)
    if (sx < 0 || sx >= w || sy < 0 || sy >= h) return

    const idx = (x: number, y: number) => (y * w + x) * 4
    const ti   = idx(sx, sy)
    const tR=px[ti], tG=px[ti+1], tB=px[ti+2], tA=px[ti+3]
    const [fR, fG, fB] = hexToRgb(fgRef.current)
    const fA = Math.round(255 * boRef.current / 100)
    if (tR===fR && tG===fG && tB===fB && tA===fA) return

    const TOL = wandTolRef.current
    const match = (i: number) =>
      Math.abs(px[i]-tR)<=TOL && Math.abs(px[i+1]-tG)<=TOL &&
      Math.abs(px[i+2]-tB)<=TOL && Math.abs(px[i+3]-tA)<=TOL

    const sel = selMask.current
    const visited = new Uint8Array(w * h)
    const queue: number[] = [sx + sy * w]
    let head = 0

    while (head < queue.length) {
      const pos  = queue[head++]
      const x    = pos % w
      const y    = Math.floor(pos / w)
      if (visited[pos]) continue
      if (sel && sel[pos] < 128) continue   // confine fill to the active selection
      const i = pos * 4
      if (!match(i)) continue
      visited[pos] = 1
      px[i]=fR; px[i+1]=fG; px[i+2]=fB; px[i+3]=fA
      if (x+1 < w) queue.push(pos+1)
      if (x-1 >= 0) queue.push(pos-1)
      if (y+1 < h) queue.push(pos+w)
      if (y-1 >= 0) queue.push(pos-w)
    }

    F.writeTex(id, px)
  }

  function selModeFromEvent(e: { shiftKey: boolean; altKey: boolean }): 'replace' | 'add' | 'sub' | 'intersect' {
    if (e.shiftKey && e.altKey) return 'intersect'
    if (e.shiftKey) return 'add'
    if (e.altKey) return 'sub'
    return 'replace'
  }

  function combineSelection(next: Uint8Array): Uint8Array {
    const prev = selMask.current
    const mode = selModeRef.current
    if (!prev || mode === 'replace') return next
    const out = new Uint8Array(next.length)
    if (mode === 'add')            for (let i = 0; i < out.length; i++) out[i] = Math.max(prev[i], next[i])
    else if (mode === 'sub')       for (let i = 0; i < out.length; i++) out[i] = Math.min(prev[i], 255 - next[i])
    else /* intersect */           for (let i = 0; i < out.length; i++) out[i] = Math.min(prev[i], next[i])
    return out
  }


  function rebuildSelCanvas() {
    const m = selMask.current
    const { w, h } = docSize.current
    if (!m) { selCanvas.current = null; selPathRef.current = null; return }
    const cv = selCanvas.current ?? document.createElement('canvas')
    cv.width = w; cv.height = h
    const ctx = cv.getContext('2d')!
    const img = ctx.createImageData(w, h); const d = img.data
    // Graded tint: a feathered mask shows a proportionally lighter overlay.
    for (let p = 0; p < m.length; p++) { const v = m[p]; if (v) { const o=p*4; d[o]=90; d[o+1]=160; d[o+2]=255; d[o+3]=(v*52/255)|0 } }
    ctx.putImageData(img, 0, 0)
    selCanvas.current = cv
    selPathRef.current = buildSelOutline(m, w, h)   // marching-ants outline
  }

  function setSelectionMask(mask: Uint8Array | null) {
    // empty mask → treat as no selection
    if (mask && !mask.some(v => v)) mask = null
    if (!mask && selMask.current) lastSelMask.current = selMask.current  // for "Reselect"
    selMask.current = mask
    rebuildSelCanvas()
    setHasSel(!!mask)
    redrawOverlay()
  }

  function deselect() { setSelectionMask(null); setSelection(null) }

  function reselect() { if (!selMask.current && lastSelMask.current) setSelectionMask(lastSelMask.current) }

  function selectAll() {
    const { w, h } = docSize.current
    const m = new Uint8Array(w * h); m.fill(255)
    selModeRef.current = 'replace'
    setSelectionMask(m)
  }

  function invertSelection() {
    const { w, h } = docSize.current
    const prev = selMask.current
    const m = new Uint8Array(w * h)
    if (prev) { for (let i = 0; i < m.length; i++) m[i] = 255 - prev[i] } else m.fill(255)
    setSelectionMask(m)
  }

  // Selection from the active layer's alpha (graded - soft edges select softly).
  function selectFromAlpha() {
    const id = activeRef.current; if (!id) return
    const px = F.readTex(id); if (!px) return
    const { w, h } = docSize.current
    const m = new Uint8Array(w * h)
    for (let p = 0; p < m.length; p++) m[p] = px[p * 4 + 3]
    selModeRef.current = 'replace'
    setSelectionMask(m)
  }

  function growSelection(r: number)   { const m = selMask.current; if (!m) return; const { w, h } = docSize.current; setSelectionMask(maskMorph(m, w, h, r, true)) }

  function shrinkSelection(r: number) { const m = selMask.current; if (!m) return; const { w, h } = docSize.current; setSelectionMask(maskMorph(m, w, h, r, false)) }

  function featherSelection(r: number){ const m = selMask.current; if (!m) return; const { w, h } = docSize.current; setSelectionMask(maskBlur(m, w, h, r)) }


  // Fill the selection (or the whole layer when none) with the foreground colour,
  // honouring graded (feathered) selection coverage. Clear = erase alpha alike.
  function fillSelection(clear: boolean) {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked || layer.children) return
    const px = F.readTex(id); if (!px) return
    F.pushUndo(id)
    const sel = selMask.current
    const [fR, fG, fB] = hexToRgb(fgRef.current)
    const opac = boRef.current / 100
    for (let p = 0; p < px.length / 4; p++) {
      const cov = sel ? sel[p] / 255 : 1
      if (cov <= 0) continue
      const i = p * 4
      if (clear) {
        px[i + 3] = Math.round(px[i + 3] * (1 - cov))
        continue
      }
      const sA = cov * opac
      const dA = px[i + 3] / 255
      const outA = sA + dA * (1 - sA)
      if (outA < 0.0001) { px[i + 3] = 0; continue }
      px[i]     = Math.round((fR * sA + px[i]     * dA * (1 - sA)) / outA)
      px[i + 1] = Math.round((fG * sA + px[i + 1] * dA * (1 - sA)) / outA)
      px[i + 2] = Math.round((fB * sA + px[i + 2] * dA * (1 - sA)) / outA)
      px[i + 3] = Math.round(outA * 255)
    }
    F.writeTex(id, px)
  }


  function commitShapeSelection(rect: {x:number;y:number;w:number;h:number}, ellipse: boolean) {
    const { w, h } = docSize.current
    if (rect.w < 1 || rect.h < 1) { setSelection(null); return }
    const m = new Uint8Array(w*h)
    const x0=Math.max(0,Math.floor(rect.x)), y0=Math.max(0,Math.floor(rect.y))
    const x1=Math.min(w,Math.ceil(rect.x+rect.w)), y1=Math.min(h,Math.ceil(rect.y+rect.h))
    if (ellipse) {
      const cx=rect.x+rect.w/2, cy=rect.y+rect.h/2, rx=rect.w/2, ry=rect.h/2
      for (let y=y0;y<y1;y++) for (let x=x0;x<x1;x++){ const nx=(x+0.5-cx)/rx, ny=(y+0.5-cy)/ry; if(nx*nx+ny*ny<=1) m[y*w+x]=255 }
    } else {
      for (let y=y0;y<y1;y++) for (let x=x0;x<x1;x++) m[y*w+x]=255
    }
    setSelection(null)
    setSelectionMask(combineSelection(m))
  }

  function commitLasso(pts: {x:number;y:number}[]) {
    const { w, h } = docSize.current
    if (pts.length < 3) return
    const m = new Uint8Array(w*h)
    let minY=h, maxY=0; for (const p of pts){ minY=Math.min(minY,p.y); maxY=Math.max(maxY,p.y) }
    minY=Math.max(0,Math.floor(minY)); maxY=Math.min(h-1,Math.ceil(maxY))
    for (let y=minY;y<=maxY;y++){
      const xs:number[]=[]
      for (let i=0;i<pts.length;i++){ const a=pts[i], b=pts[(i+1)%pts.length]
        if ((a.y<=y && b.y>y) || (b.y<=y && a.y>y)){ const t=(y-a.y)/(b.y-a.y); xs.push(a.x+t*(b.x-a.x)) } }
      xs.sort((p,q)=>p-q)
      for (let k=0;k+1<xs.length;k+=2){ const xa=Math.max(0,Math.ceil(xs[k])), xb=Math.min(w-1,Math.floor(xs[k+1])); for(let x=xa;x<=xb;x++) m[y*w+x]=255 }
    }
    setSelectionMask(combineSelection(m))
  }

  function magicSelect(cx: number, cy: number) {
    const id = activeRef.current; if (!id) return
    const px = F.readTex(id); if (!px) return
    const { w, h } = docSize.current
    const [sx, sy] = F.screenToDoc(cx, cy)
    if (sx<0||sx>=w||sy<0||sy>=h) return
    const ti=(sy*w+sx)*4, tR=px[ti],tG=px[ti+1],tB=px[ti+2],tA=px[ti+3]
    const TOL = wandTolRef.current
    const m = new Uint8Array(w*h)
    const match = (i: number) =>
      Math.abs(px[i]-tR)<=TOL && Math.abs(px[i+1]-tG)<=TOL &&
      Math.abs(px[i+2]-tB)<=TOL && Math.abs(px[i+3]-tA)<=TOL
    if (wandContigRef.current) {
      const vis = new Uint8Array(w*h)
      const q=[sx+sy*w]; let head=0
      while (head<q.length){ const pos=q[head++]; if(vis[pos])continue
        if(!match(pos*4)) continue
        vis[pos]=1; m[pos]=255; const x=pos%w,y=(pos/w)|0
        if(x+1<w)q.push(pos+1); if(x-1>=0)q.push(pos-1); if(y+1<h)q.push(pos+w); if(y-1>=0)q.push(pos-w)
      }
    } else {
      // Global select-by-colour: every matching pixel in the layer.
      for (let pos = 0; pos < m.length; pos++) if (match(pos*4)) m[pos]=255
    }
    setSelectionMask(combineSelection(m))
  }


  // Draw the active selection: translucent tint + marching-ants outline (black
  // underlay + animated white dashes), all view-transformed in one save/restore.
  function drawSelectionOverlay(ctx: CanvasRenderingContext2D) {
    const cv = selCanvas.current; if (!cv) return
    const vs = vsRef.current, rot = rotRef.current, { w, h } = viewSizeRef.current
    ctx.save()
    ctx.translate(w/2, h/2); ctx.rotate(rot); ctx.translate(-w/2, -h/2)
    ctx.translate(vs.panX, vs.panY); ctx.scale(vs.zoom, vs.zoom)
    ctx.imageSmoothingEnabled = false
    ctx.drawImage(cv, 0, 0)
    const path = selPathRef.current
    if (path) {
      const lw = 1 / Math.max(vs.zoom, 0.001)
      ctx.lineWidth = lw
      ctx.strokeStyle = 'rgba(0,0,0,0.85)'
      ctx.setLineDash([])
      ctx.stroke(path)
      ctx.strokeStyle = '#ffffff'
      ctx.setLineDash([4 * lw, 4 * lw])
      ctx.lineDashOffset = -antsPhase.current * lw
      ctx.stroke(path)
      ctx.setLineDash([])
    }
    ctx.restore()
  }


  // Pixel grid: doc-pixel boundaries, drawn only at high zoom where a document
  // pixel spans ≥ 8 screen px (Photoshop-style). Honors pan/zoom/rotation.
  function drawPixelGrid(ctx: CanvasRenderingContext2D) {
    const vs = vsRef.current
    if (!pixelGridRef.current || vs.zoom < 8) return
    const { w: vw, h: vh } = viewSizeRef.current
    const { w: dw, h: dh } = docSize.current
    // Visible doc range: corners of the viewport mapped to doc space.
    let minX = dw, minY = dh, maxX = 0, maxY = 0
    for (const [cx, cy] of [[0,0],[vw,0],[0,vh],[vw,vh]] as [number,number][]) {
      const [dx, dy] = F.screenToDoc(cx, cy)
      minX = Math.min(minX, dx); maxX = Math.max(maxX, dx)
      minY = Math.min(minY, dy); maxY = Math.max(maxY, dy)
    }
    const x0 = Math.max(0, Math.floor(minX)), x1 = Math.min(dw, Math.ceil(maxX))
    const y0 = Math.max(0, Math.floor(minY)), y1 = Math.min(dh, Math.ceil(maxY))
    if (x1 <= x0 || y1 <= y0) return
    const rot = rotRef.current
    ctx.save()
    ctx.translate(vw/2, vh/2); ctx.rotate(rot); ctx.translate(-vw/2, -vh/2)
    ctx.translate(vs.panX, vs.panY); ctx.scale(vs.zoom, vs.zoom)
    ctx.lineWidth = 1 / vs.zoom
    ctx.strokeStyle = 'rgba(128,128,128,0.35)'
    ctx.beginPath()
    for (let x = x0; x <= x1; x++) { ctx.moveTo(x, y0); ctx.lineTo(x, y1) }
    for (let y = y0; y <= y1; y++) { ctx.moveTo(x0, y); ctx.lineTo(x1, y) }
    ctx.stroke()
    ctx.restore()
  }


  // Crop tool overlay: darken everything outside the pending crop, plus the
  // rectangle, its corner handles and a rule-of-thirds grid.
  function drawCropOverlay(ctx: CanvasRenderingContext2D) {
    const r = cropRectRef.current
    if (!r || toolRef.current !== 'crop') return
    const { w: vw, h: vh } = viewSizeRef.current
    const c0 = F.docToScreen(r.x, r.y), c1 = F.docToScreen(r.x + r.w, r.y)
    const c2 = F.docToScreen(r.x + r.w, r.y + r.h), c3 = F.docToScreen(r.x, r.y + r.h)
    // Dark veil outside (even-odd fill: viewport minus crop quad).
    ctx.save()
    ctx.beginPath()
    ctx.rect(0, 0, vw, vh)
    ctx.moveTo(c0[0], c0[1]); ctx.lineTo(c1[0], c1[1]); ctx.lineTo(c2[0], c2[1]); ctx.lineTo(c3[0], c3[1]); ctx.closePath()
    ctx.fillStyle = 'rgba(0,0,0,0.55)'
    ctx.fill('evenodd')
    // Border.
    ctx.strokeStyle = '#ffffff'; ctx.lineWidth = 1.25
    ctx.beginPath(); ctx.moveTo(c0[0], c0[1]); ctx.lineTo(c1[0], c1[1]); ctx.lineTo(c2[0], c2[1]); ctx.lineTo(c3[0], c3[1]); ctx.closePath(); ctx.stroke()
    // Rule of thirds.
    ctx.strokeStyle = 'rgba(255,255,255,0.35)'; ctx.lineWidth = 1
    ctx.beginPath()
    for (const f of [1/3, 2/3]) {
      const a = F.docToScreen(r.x + r.w * f, r.y), b = F.docToScreen(r.x + r.w * f, r.y + r.h)
      ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1])
      const c = F.docToScreen(r.x, r.y + r.h * f), d = F.docToScreen(r.x + r.w, r.y + r.h * f)
      ctx.moveTo(c[0], c[1]); ctx.lineTo(d[0], d[1])
    }
    ctx.stroke()
    // Corner handles.
    ctx.fillStyle = '#fff'; ctx.strokeStyle = '#3a7bd5'
    for (const [hx, hy] of [c0, c1, c2, c3]) { ctx.beginPath(); ctx.rect(hx-4, hy-4, 8, 8); ctx.fill(); ctx.stroke() }
    ctx.restore()
  }


  /**
   * Single repaint path for the overlay. It goes through `drawCursor` so the
   * cursor is redrawn along with the guides - repainting them separately used to
   * erase the cursor until the next pointer move, which is why it kept vanishing.
   */
  function redrawOverlay() { F.repaintOverlay() }

  return { floodFill, selModeFromEvent, combineSelection, rebuildSelCanvas, setSelectionMask, deselect, reselect, selectAll, invertSelection, selectFromAlpha, growSelection, shrinkSelection, featherSelection, fillSelection, commitShapeSelection, commitLasso, magicSelect, drawSelectionOverlay, drawPixelGrid, drawCropOverlay, redrawOverlay }
}
