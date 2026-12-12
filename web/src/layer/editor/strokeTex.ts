import { Pencil } from 'lucide-react'
import { hexToRgb } from '../../ui'
import { VERT_COMP } from '../renderer/shaders'
import { type BrushPreset } from '../paint/brushPresets'
import type { EditorState, EditorApi } from './context'

export function makeStrokeTex(S: EditorState, F: EditorApi) {
  const { boRef, brushFlowRef, brushRef, bsRef, compositeScissor, dabCarry, dabSeed, dabSpriteCache, docSize, fgRef, glRef, lastDabIdx, penTiltRef, strokeBBox, strokeCanvasRef, strokeDirty, strokeDocPts, strokeFlushes, strokeRaf, strokeTexRef } = S

  // ── StrokeTex helpers ─────────────────────────────────────────────────────

  function ensureStrokeTex(gl: WebGL2RenderingContext, w: number, h: number): WebGLTexture {
    if (!strokeTexRef.current) {
      const tex = gl.createTexture()!
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      strokeTexRef.current = tex
    }
    if (!strokeCanvasRef.current) {
      strokeCanvasRef.current = document.createElement('canvas')
      // First getContext fixes the flags: this canvas is read back every frame.
      strokeCanvasRef.current.getContext('2d', { willReadFrequently: true })
    }
    const sc = strokeCanvasRef.current
    if (sc.width !== w || sc.height !== h) { sc.width = w; sc.height = h }
    return strokeTexRef.current
  }


  // Upload strokeCanvas pixels to strokeTex (no Y-flip: doc-top at t=0 matches VERT_COMP)
  function uploadStrokeTex(gl: WebGL2RenderingContext, w: number, h: number) {
    const sc = strokeCanvasRef.current
    const tex = strokeTexRef.current
    if (!sc || !tex) return
    const ctx = sc.getContext('2d')!
    const imgd = ctx.getImageData(0, 0, w, h)
    gl.bindTexture(gl.TEXTURE_2D, tex)
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, imgd.data)
  }


  // Upload only the region of the stroke canvas touched since the last call, so a
  // brush dab costs an O(brush-size) readback/upload instead of the full document.
  // Returns the uploaded rectangle (doc-space) so the caller can scissor the
  // recomposite to the same region, or null when nothing changed.
  function uploadStrokeDirty(gl: WebGL2RenderingContext): { x0: number; y0: number; x1: number; y1: number } | null {
    const sc = strokeCanvasRef.current
    const tex = strokeTexRef.current
    if (!sc || !tex) return null
    const { w, h } = docSize.current
    const d = strokeDirty.current
    strokeDirty.current = null
    if (!d) return null
    const x0 = Math.max(0, Math.floor(d.x0)), y0 = Math.max(0, Math.floor(d.y0))
    const x1 = Math.min(w, Math.ceil(d.x1)),  y1 = Math.min(h, Math.ceil(d.y1))
    const ww = x1 - x0, hh = y1 - y0
    if (ww <= 0 || hh <= 0) return null
    const ctx = sc.getContext('2d')!
    const imgd = ctx.getImageData(x0, y0, ww, hh) // RGBA → 4-byte aligned rows
    gl.bindTexture(gl.TEXTURE_2D, tex)
    gl.texSubImage2D(gl.TEXTURE_2D, 0, x0, y0, ww, hh, gl.RGBA, gl.UNSIGNED_BYTE, imgd.data)
    return { x0, y0, x1, y1 }
  }


  // Coalesce all stamping done this frame into a single GPU upload + recomposite.
  // The first frame of a stroke recomposites the whole document (the pass chain
  // gains the stroke-preview pass, so the ping-pong baseline must be rebuilt in
  // full); every subsequent frame scissors the recomposite to just the region
  // stamped that frame - the rest of the document is untouched and retained.
  function scheduleStrokeFlush() {
    if (strokeRaf.current != null) return
    strokeRaf.current = requestAnimationFrame(() => {
      strokeRaf.current = null
      const gl = glRef.current
      if (!gl) return
      const rect = uploadStrokeDirty(gl)
      compositeScissor.current = strokeFlushes.current > 0 ? rect : null
      F.renderComposite()
      compositeScissor.current = null
      strokeFlushes.current++
    })
  }


  function quantizeRadius(r: number): number {
    // Fine steps for small brushes, integer steps for large ones.
    return r < 8 ? Math.round(r * 2) / 2 : Math.round(r)
  }


  function getDabSprite(r: number, hardness: number, color: string, erase: boolean): HTMLCanvasElement {
    const qr = Math.max(0.5, quantizeRadius(r))
    const fill = erase ? '#ffffff' : color
    const key = `${qr}|${hardness}|${fill}`
    const cache = dabSpriteCache.current
    const hit = cache.get(key)
    if (hit) {
      // Mark as most-recently-used (Map keeps insertion order → re-insert moves it last).
      cache.delete(key); cache.set(key, hit)
      return hit
    }
    // LRU eviction: drop the least-recently-used entries instead of clearing the
    // whole cache, so a varied brush stroke doesn't repeatedly rebuild sprites.
    while (cache.size >= 320) {
      const oldest = cache.keys().next().value
      if (oldest === undefined) break
      cache.delete(oldest)
    }

    const size = Math.max(1, Math.ceil(qr * 2))
    const cv = document.createElement('canvas')
    cv.width = size; cv.height = size
    const g = cv.getContext('2d')!
    const cx = size / 2, cy = size / 2
    const [cr, cg, cb] = hexToRgb(fill)
    const grad = g.createRadialGradient(cx, cy, 0, cx, cy, qr)
    // hardness 100 → solid almost to the edge (crisp); hardness 0 → fade from center.
    const solid = Math.min(0.98, hardness / 100)
    grad.addColorStop(0, `rgba(${cr},${cg},${cb},1)`)
    if (solid > 0) grad.addColorStop(solid, `rgba(${cr},${cg},${cb},1)`)
    // A mid stop softens the falloff so even hard brushes get a 1px anti-aliased edge.
    grad.addColorStop(Math.min(1, solid + (1 - solid) * 0.5), `rgba(${cr},${cg},${cb},0.55)`)
    grad.addColorStop(1, `rgba(${cr},${cg},${cb},0)`)
    g.fillStyle = grad
    g.beginPath(); g.arc(cx, cy, qr, 0, Math.PI * 2); g.fill()
    cache.set(key, cv)
    return cv
  }


  // Expand the dirty rectangle to cover a dab at (x,y) of the given radius.
  // Two rectangles are tracked: `strokeDirty` (consumed and reset every frame by
  // uploadStrokeDirty) and `strokeBBox` (the union over the *whole* stroke, reset
  // only when the stroke is committed) so the final merge can restrict its pixel
  // loop to the touched region instead of scanning the entire document.
  function markStrokeDirty(x: number, y: number, r: number) {
    const x0 = x - r - 1, y0 = y - r - 1, x1 = x + r + 1, y1 = y + r + 1
    const d = strokeDirty.current
    if (!d) { strokeDirty.current = { x0, y0, x1, y1 } }
    else {
      if (x0 < d.x0) d.x0 = x0
      if (y0 < d.y0) d.y0 = y0
      if (x1 > d.x1) d.x1 = x1
      if (y1 > d.y1) d.y1 = y1
    }
    const b = strokeBBox.current
    if (!b) { strokeBBox.current = { x0, y0, x1, y1 } }
    else {
      if (x0 < b.x0) b.x0 = x0
      if (y0 < b.y0) b.y0 = y0
      if (x1 > b.x1) b.x1 = x1
      if (y1 > b.y1) b.y1 = y1
    }
  }


  // Stamp one dab at (x,y) in doc space with the given radius & alpha.
  function stampDab(
    ctx: CanvasRenderingContext2D, bp: BrushPreset,
    x: number, y: number, radius: number, alpha: number, color: string, erase: boolean,
  ) {
    if (radius < 0.4 || alpha <= 0.002) return
    markStrokeDirty(x, y, radius)
    const sprite = getDabSprite(radius, bp.hardness, color, erase)
    ctx.globalAlpha = Math.min(1, alpha)
    const ellip = bp.roundness < 1 || bp.angle !== 0
    if (ellip) {
      ctx.save()
      ctx.translate(x, y)
      if (bp.angle) ctx.rotate(bp.angle * Math.PI / 180)
      ctx.scale(1, bp.roundness)
      ctx.drawImage(sprite, -radius, -radius, radius * 2, radius * 2)
      ctx.restore()
    } else {
      ctx.drawImage(sprite, x - radius, y - radius, radius * 2, radius * 2)
    }
  }


  // ── Dab/stamp stroke renderer ─────────────────────────────────────────────
  // Distributes soft dabs along the (already-smoothed) path at an interval of
  // `spacing × radius`, interpolating position and pressure between samples.
  // Flow controls per-dab alpha (accumulation); pressure can modulate size/alpha.
  // Stamp dabs onto the offscreen stroke canvas. With `clear`, the canvas and the
  // incremental cursor are reset (stroke start). Otherwise only the dabs for the
  // points added since the last call are stamped, so each pointermove costs
  // O(new points) rather than O(stroke length) - this is what keeps long, fast
  // stylus strokes smooth instead of getting heavier as the stroke grows.
  // `final` includes the very last path segment: live stamping stays one segment
  // behind the newest point so the Catmull-Rom curve through it is stamped only
  // once its following control point is known (no re-stamp, no visible kink).
  function stampStroke(erase: boolean, clear: boolean, final = false) {
    const sc = strokeCanvasRef.current
    if (!sc) return
    const pts = strokeDocPts.current
    const ctx = sc.getContext('2d')!
    if (clear) {
      ctx.clearRect(0, 0, sc.width, sc.height)
      dabCarry.current = 0
      dabSeed.current  = 0x2545f491
      lastDabIdx.current = -1
    }
    if (pts.length === 0) return
    ctx.globalCompositeOperation = 'source-over'

    const bp        = brushRef.current
    const color     = erase ? '#ffffff' : fgRef.current
    const baseRad   = Math.max(0.5, bsRef.current / 2)
    const strokeOpac= Math.min(1, boRef.current / 100)
    const flow      = Math.max(0.01, brushFlowRef.current / 100)
    // PRNG state persists across stamps so jitter stays continuous along the stroke.
    const rnd = () => { const s = (dabSeed.current * 1103515245 + 12345) & 0x7fffffff; dabSeed.current = s; return s / 0x7fffffff }

    const radAt = (p: number) => {
      let r = baseRad
      if (bp.pressureSize) r *= (0.15 + 0.85 * p)
      // Apple-Pencil tilt: laying the stylus on its side broadens the dab, like
      // shading with the flat of a pencil. Zero for mouse/finger (no tilt).
      if (penTiltRef.current > 0.02) r *= (1 + penTiltRef.current * 0.9)
      if (bp.sizeJitter)   r *= (1 - bp.sizeJitter * rnd())
      return r
    }
    const alphaAt = (p: number) => {
      let a = flow * strokeOpac
      if (bp.pressureOpacity) a *= (0.1 + 0.9 * p)
      if (bp.opacityJitter)   a *= (1 - bp.opacityJitter * rnd())
      return a
    }
    const place = (x: number, y: number, p: number) => {
      const r = radAt(p)
      let ox = x, oy = y
      if (bp.scatter) {
        const ang = rnd() * Math.PI * 2
        const dist = rnd() * bp.scatter * r
        ox += Math.cos(ang) * dist; oy += Math.sin(ang) * dist
      }
      stampDab(ctx, bp, ox, oy, r, alphaAt(p), color, erase)
    }

    // First dab at the very start of the stroke.
    if (lastDabIdx.current < 0) { place(pts[0].x, pts[0].y, pts[0].p); lastDabIdx.current = 0 }

    // Walk only the segments added since the previous stamp. Each segment is a
    // Catmull-Rom arc through its neighbours (falls back to a chord at the ends),
    // subdivided into a short polyline that the dab spacer walks with its
    // arc-length carry - so the painted line is a smooth curve, not chords.
    const last = final ? pts.length - 1 : pts.length - 2
    for (let i = lastDabIdx.current + 1; i <= last; i++) {
      const p0 = pts[i - 2] ?? pts[i - 1], p1 = pts[i - 1], p2 = pts[i], p3 = pts[i + 1] ?? pts[i]
      const chord = Math.hypot(p2.x - p1.x, p2.y - p1.y)
      if (chord < 1e-4) continue
      const steps = Math.min(24, Math.max(1, Math.ceil(chord / 3)))
      let px = p1.x, py = p1.y
      const avgP    = (p1.p + p2.p) / 2
      const spacing = Math.max(0.5, bp.spacing * radAt(avgP) * 2) // step in px (radius→diameter scale)
      for (let s = 1; s <= steps; s++) {
        const t = s / steps, t2 = t * t, t3 = t2 * t
        const cx = 0.5 * ((2 * p1.x) + (-p0.x + p2.x) * t + (2*p0.x - 5*p1.x + 4*p2.x - p3.x) * t2 + (-p0.x + 3*p1.x - 3*p2.x + p3.x) * t3)
        const cy = 0.5 * ((2 * p1.y) + (-p0.y + p2.y) * t + (2*p0.y - 5*p1.y + 4*p2.y - p3.y) * t2 + (-p0.y + 3*p1.y - 3*p2.y + p3.y) * t3)
        const cp = p1.p + (p2.p - p1.p) * t
        const dx = cx - px, dy = cy - py
        const segLen = Math.hypot(dx, dy)
        if (segLen >= 1e-4) {
          let dist = dabCarry.current
          while (dist < segLen) {
            if (dist >= 0) {
              const f = dist / segLen
              place(px + dx * f, py + dy * f, cp)
            }
            dist += spacing
          }
          dabCarry.current = dist - segLen
        }
        px = cx; py = cy
      }
    }
    lastDabIdx.current = Math.max(lastDabIdx.current, last)
  }

  return { ensureStrokeTex, uploadStrokeTex, uploadStrokeDirty, scheduleStrokeFlush, quantizeRadius, getDabSprite, markStrokeDirty, stampDab, stampStroke }
}
