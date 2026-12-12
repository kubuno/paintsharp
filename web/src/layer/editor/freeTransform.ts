import { rgbToHex, Navigator } from '../../ui'
import { findInTree } from '../model/tree'
import { VERT_COMP } from '../renderer/shaders'
import type { EditorState, EditorApi } from './context'

export function makeFreeTransform(S: EditorState, F: EditorApi) {
  const { activeRef, doc, docSize, fbPair, glRef, lastSrc, layersRef, pushColorHistory, rotRef, setFgColor, setTool, setViewRot, setViewState, viewSizeRef, viewportRef, xf, xfActive, xfDrag, xfSnap } = S
 // eslint-disable-line react-hooks/exhaustive-deps

  // ── Free transform (move / scale / rotate the active layer) ─────────────────
  function xfPoint(dx: number, dy: number): [number,number] {
    const { tx,ty,scale,rot } = xf.current; const { w, h } = docSize.current
    const px=w/2, py=h/2, x=(dx-px)*scale, y=(dy-py)*scale, c=Math.cos(rot), s=Math.sin(rot)
    return [px+tx + x*c - y*s, py+ty + x*s + y*c]
  }

  function xfCornersScreen(): [number,number][] {
    const { w, h } = docSize.current
    return ([[0,0],[w,0],[w,h],[0,h]] as [number,number][]).map(([dx,dy]) => { const [x,y]=xfPoint(dx,dy); return F.docToScreen(x,y) })
  }

  function applyXf() {
    const id=activeRef.current, snap=xfSnap.current; if(!id||!snap) return
    const { w, h } = docSize.current
    const src=document.createElement('canvas'); src.width=w; src.height=h
    src.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(snap), w, h), 0, 0)
    const dst=document.createElement('canvas'); dst.width=w; dst.height=h
    const c=dst.getContext('2d', { willReadFrequently: true })!
    const { tx,ty,scale,rot } = xf.current, px=w/2, py=h/2
    c.translate(px+tx, py+ty); c.rotate(rot); c.scale(scale,scale); c.translate(-px,-py)
    c.drawImage(src, 0, 0)
    F.writeTex(id, new Uint8Array(c.getImageData(0,0,w,h).data.buffer))
  }

  function enterTransform() {
    const id=activeRef.current; if(!id) return
    const lay=findInTree(layersRef.current, id)
    if(lay?.locked || lay?.lockPosition) return   // position locked → no move/transform
    const px=F.readTex(id); if(!px) return
    xfSnap.current=px; xf.current={tx:0,ty:0,scale:1,rot:0}; xfActive.current=true; F.redrawOverlay()
  }

  function commitTransform() {
    if(!xfActive.current) return
    const id=activeRef.current, snap=xfSnap.current
    if(id&&snap){ F.writeTex(id, new Uint8Array(snap)); F.pushUndo(); applyXf() }
    xfActive.current=false; xfSnap.current=null; xfDrag.current=null; F.redrawOverlay()
  }

  function cancelTransform() {
    if(!xfActive.current) return
    const id=activeRef.current, snap=xfSnap.current
    if(id&&snap) F.writeTex(id, new Uint8Array(snap))
    xfActive.current=false; xfSnap.current=null; xfDrag.current=null; F.redrawOverlay()
  }

  function drawTransformOverlay(ctx: CanvasRenderingContext2D) {
    if(!xfActive.current) return
    const cs=xfCornersScreen()
    ctx.strokeStyle='rgba(90,160,255,0.95)'; ctx.lineWidth=1.5; ctx.setLineDash([])
    ctx.beginPath(); cs.forEach((p,i)=>i?ctx.lineTo(p[0],p[1]):ctx.moveTo(p[0],p[1])); ctx.closePath(); ctx.stroke()
    ctx.fillStyle='#fff'; ctx.strokeStyle='#3a7bd5'
    for(const [x,y] of cs){ ctx.beginPath(); ctx.rect(x-4,y-4,8,8); ctx.fill(); ctx.stroke() }
  }


  // ── Eyedropper ────────────────────────────────────────────────────────────
  // keepTool: Alt+click sampling from the brush/eraser must not switch tools.
  function pickColor(cx: number, cy: number, keepTool = false) {
    const gl = glRef.current
    const fb = fbPair.current
    if (!gl || !fb) return
    const { w, h } = docSize.current
    const [dx, dy] = F.screenToDoc(cx, cy)
    if (dx < 0 || dx >= w || dy < 0 || dy >= h) return

    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[lastSrc.current].fb)
    const px = new Uint8Array(4)
    // fb stores doc-top at row 0 (via VERT_COMP convention), so dy maps directly
    gl.readPixels(dx, dy, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    const picked = rgbToHex(px[0], px[1], px[2])
    setFgColor(picked); pushColorHistory(picked)
    if (!keepTool) setTool('brush')
  }


  // ── Export (PNG · JPEG) ───────────────────────────────────────────────────
  function exportImage(format: 'png' | 'jpeg') {
    const gl = glRef.current
    const fb = fbPair.current
    if (!gl || !fb) return
    const { w, h } = docSize.current

    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[lastSrc.current].fb)
    const raw = new Uint8Array(w * h * 4)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, raw)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)

    const c2 = document.createElement('canvas')
    c2.width = w; c2.height = h
    const ctx2 = c2.getContext('2d')!
    // readPixels reads from fb-bottom first; with VERT_COMP, fb-bottom = doc-top
    // so raw[0] = doc-top = Canvas2D row 0 → no flip needed
    const imgd = new ImageData(new Uint8ClampedArray(raw.buffer), w, h)
    if (format === 'jpeg') {
      // JPEG has no alpha channel: composite over white first.
      const tmp = document.createElement('canvas'); tmp.width = w; tmp.height = h
      tmp.getContext('2d')!.putImageData(imgd, 0, 0)
      ctx2.fillStyle = '#ffffff'; ctx2.fillRect(0, 0, w, h)
      ctx2.drawImage(tmp, 0, 0)
    } else {
      ctx2.putImageData(imgd, 0, 0)
    }
    const a = document.createElement('a')
    a.download = (doc?.title ?? 'export') + (format === 'jpeg' ? '.jpg' : '.png')
    a.href = format === 'jpeg' ? c2.toDataURL('image/jpeg', 0.92) : c2.toDataURL('image/png')
    a.click()
  }

  function exportPng() { exportImage('png') }


  // Draw a downscaled snapshot of the composited document into the Navigator canvas.
  function drawNavThumb(canvas: HTMLCanvasElement) {
    const gl = glRef.current, fb = fbPair.current; if (!gl || !fb) return
    const { w, h } = docSize.current
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb[lastSrc.current].fb)
    const raw = new Uint8Array(w*h*4)
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, raw)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    const tmp = document.createElement('canvas'); tmp.width = w; tmp.height = h
    tmp.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(raw.buffer), w, h), 0, 0)
    const ctx = canvas.getContext('2d')!; ctx.clearRect(0,0,canvas.width,canvas.height)
    ctx.imageSmoothingEnabled = true
    ctx.drawImage(tmp, 0, 0, canvas.width, canvas.height)
  }

  // Centre the view on a doc point (used by the Navigator). Rotation pivot = centre.
  function navCenter(docX: number, docY: number) {
    const { w, h } = viewSizeRef.current
    setViewState(prev => ({ ...prev, panX: w/2 - prev.zoom*docX, panY: h/2 - prev.zoom*docY }))
  }


  // Fit the document to the viewport and straighten any rotation.
  function fitToScreen() {
    const vp = viewportRef.current
    if (!vp) return
    const { width, height } = vp.getBoundingClientRect()
    const { w, h } = docSize.current
    const zoom = Math.max(0.05, Math.min(1.5, Math.min((width-60)/w, (height-60)/h)))
    setViewState({ zoom, panX:(width-w*zoom)/2, panY:(height-h*zoom)/2 })
    rotRef.current = 0; setViewRot(0)
  }

  return { xfPoint, xfCornersScreen, applyXf, enterTransform, commitTransform, cancelTransform, drawTransformOverlay, pickColor, exportImage, exportPng, drawNavThumb, navCenter, fitToScreen }
}
