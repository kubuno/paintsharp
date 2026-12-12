// Keyframe editor: palette, interpolation engine, canvas scene renderer and hit-testing.
import { type AnimData, type AnimLayer, type AnimProperty, type EasingDef } from '../../api'
import { signedUrl } from '@kubuno/sdk'
import { C as SHELL_C } from '../../ui'

export const C = SHELL_C   // shared Paintsharp palette for the editor chrome

// ─────────────────────────────────────────────────────────────────────────────
// Interpolation engine
// ─────────────────────────────────────────────────────────────────────────────

export function lerp(a: number, b: number, t: number): number { return a + (b - a) * t }

export function cubicBezierX(cx1: number, cx2: number, u: number): number {
  return 3 * cx1 * u * (1 - u) ** 2 + 3 * cx2 * u * u * (1 - u) + u * u * u
}
export function cubicBezierY(cy1: number, cy2: number, u: number): number {
  return 3 * cy1 * u * (1 - u) ** 2 + 3 * cy2 * u * u * (1 - u) + u * u * u
}
export function cubicBezierDx(cx1: number, cx2: number, u: number): number {
  return 3 * cx1 * (1 - u) ** 2 - 6 * cx1 * u * (1 - u) + 3 * cx2 * (2 * u - 3 * u * u) + 3 * u * u
}
export function solveBezierT(cx1: number, cx2: number, t: number): number {
  let u = t
  for (let i = 0; i < 8; i++) {
    const x = cubicBezierX(cx1, cx2, u) - t
    const d = cubicBezierDx(cx1, cx2, u)
    if (Math.abs(d) < 1e-6) break
    u -= x / d
    u = Math.max(0, Math.min(1, u))
  }
  return u
}

export function applyEasing(easing: EasingDef, t: number): number {
  if (easing.type === 'linear') return t
  if (easing.type === 'hold')   return 0
  if (easing.type === 'spring') return t
  const { cx1, cy1, cx2, cy2 } = easing
  const u = solveBezierT(cx1, cx2, t)
  return cubicBezierY(cy1, cy2, u)
}

export function interpolateNum(prop: AnimProperty<number>, frame: number): number {
  const kfs = prop.keyframes
  if (kfs.length === 0) return prop.staticValue
  if (frame <= kfs[0].frame) return kfs[0].value
  if (frame >= kfs[kfs.length - 1].frame) return kfs[kfs.length - 1].value
  let i = 0
  while (i < kfs.length - 1 && kfs[i + 1].frame <= frame) i++
  const a = kfs[i], b = kfs[i + 1]
  const t = (frame - a.frame) / (b.frame - a.frame)
  if (a.interpolation === 'hold') return a.value
  if (a.interpolation === 'linear') return lerp(a.value, b.value, t)
  const eased = applyEasing(a.easing, t)
  return lerp(a.value, b.value, eased)
}

export function interpolateStr(prop: AnimProperty<string>, frame: number): string {
  const kfs = prop.keyframes
  if (kfs.length === 0) return prop.staticValue
  if (frame <= kfs[0].frame) return kfs[0].value
  return kfs[kfs.length - 1].value
}

// ─────────────────────────────────────────────────────────────────────────────
// Scene renderer (Canvas 2D)
// ─────────────────────────────────────────────────────────────────────────────

export class SceneRenderer {
  private ctx:    CanvasRenderingContext2D
  private width:  number
  private height: number
  private dpr:    number
  private imgCache = new Map<string, HTMLImageElement>()

  constructor(canvas: HTMLCanvasElement, w: number, h: number, dprOverride?: number) {
    this.dpr    = dprOverride ?? Math.min(window.devicePixelRatio || 1, 2)
    this.width  = w
    this.height = h
    canvas.width  = w * this.dpr
    canvas.height = h * this.dpr
    canvas.style.width  = `${w}px`
    canvas.style.height = `${h}px`
    this.ctx = canvas.getContext('2d')!
    this.ctx.scale(this.dpr, this.dpr)
  }

  // Pre-populate the image cache with already-decoded images (used by the exporter
  // so frames render synchronously instead of waiting on async image loads).
  setImages(map: Map<string, HTMLImageElement>): void {
    for (const [k, v] of map) this.imgCache.set(k, v)
  }

  render(anim: AnimData, frame: number, bg: string, selectedId?: string | null, onionFrames?: number[]): void {
    const ctx = this.ctx
    ctx.clearRect(0, 0, this.width, this.height)
    ctx.fillStyle = bg
    ctx.fillRect(0, 0, this.width, this.height)

    // Onion skin: neighbouring frames as ghosts.
    if (onionFrames && onionFrames.length) {
      for (const of of onionFrames) {
        if (of === frame || of < 0) continue
        const ghosts = [...anim.layers].filter(l => l.visible && of >= l.inPoint && of < l.outPoint).reverse()
        ctx.save()
        ctx.globalAlpha = 0.22
        for (const layer of ghosts) this.drawLayerTransformed(layer, of, ctx)
        ctx.restore()
      }
    }

    const visible = [...anim.layers]
      .filter(l => l.visible && frame >= l.inPoint && frame < l.outPoint)
      .reverse()

    for (const layer of visible) this.drawLayerTransformed(layer, frame, ctx)

    // Selection frame (world space, for a constant stroke width).
    if (selectedId) {
      const layer = anim.layers.find(l => l.id === selectedId)
      if (layer && frame >= layer.inPoint && frame < layer.outPoint) {
        const { w, h } = kfLayerSize(layer, frame)
        const corners = [[0, 0], [w, 0], [w, h], [0, h]].map(([lx, ly]) => kfLocalToWorld(layer, frame, lx, ly))
        ctx.save()
        ctx.globalAlpha = 1
        ctx.strokeStyle = '#4a90e8'; ctx.lineWidth = 1.5; ctx.setLineDash([5, 3])
        ctx.beginPath()
        ctx.moveTo(corners[0].x, corners[0].y)
        for (let i = 1; i < 4; i++) ctx.lineTo(corners[i].x, corners[i].y)
        ctx.closePath(); ctx.stroke()
        ctx.setLineDash([])
        // 8 resize handles.
        ctx.fillStyle = '#fff'; ctx.strokeStyle = '#4a90e8'; ctx.lineWidth = 1.5
        for (const hp of kfHandleWorld(layer, frame)) { ctx.beginPath(); ctx.rect(hp.x - 4, hp.y - 4, 8, 8); ctx.fill(); ctx.stroke() }
        ctx.restore()
      }
    }
  }

  // Draws a layer with its full transform (reused by the onion skin).
  private drawLayerTransformed(layer: AnimLayer, frame: number, ctx: CanvasRenderingContext2D): void {
    ctx.save()
    const px  = interpolateNum(layer.properties.positionX, frame)
    const py  = interpolateNum(layer.properties.positionY, frame)
    const rot = interpolateNum(layer.properties.rotation, frame) * Math.PI / 180
    const sx  = interpolateNum(layer.properties.scaleX, frame)
    const sy  = interpolateNum(layer.properties.scaleY, frame)
    const ax  = interpolateNum(layer.properties.anchorX, frame)
    const ay  = interpolateNum(layer.properties.anchorY, frame)
    const op  = interpolateNum(layer.properties.opacity, frame)
    ctx.globalAlpha *= op / 100
    ctx.translate(px, py)
    ctx.rotate(rot)
    ctx.scale(sx, sy)
    ctx.translate(-ax, -ay)
    this.renderLayer(layer, frame, ctx)
    ctx.restore()
  }

  private renderLayer(layer: AnimLayer, frame: number, ctx: CanvasRenderingContext2D): void {
    const d = layer.data

    if (d.type === 'solid' || d.type === 'shape') {
      const fill = layer.properties.fillColor
        ? interpolateStr(layer.properties.fillColor, frame) : '#ffffff'
      const sw   = layer.properties.strokeWidth
        ? interpolateNum(layer.properties.strokeWidth, frame) : 0
      const stroke = layer.properties.strokeColor
        ? interpolateStr(layer.properties.strokeColor, frame) : null

      ctx.beginPath()
      if (d.type === 'solid') {
        ctx.rect(0, 0, d.width, d.height)
      } else if (d.shape === 'rect') {
        const r = d.cornerRadius ?? 0
        if (r > 0) ctx.roundRect(0, 0, d.width, d.height, r)
        else       ctx.rect(0, 0, d.width, d.height)
      } else if (d.shape === 'ellipse') {
        ctx.ellipse(d.width / 2, d.height / 2, d.width / 2, d.height / 2, 0, 0, Math.PI * 2)
      }
      ctx.fillStyle = fill
      ctx.fill()
      if (stroke && sw > 0) {
        ctx.strokeStyle = stroke
        ctx.lineWidth   = sw
        ctx.stroke()
      }
    } else if (d.type === 'text') {
      const fontSize = layer.properties.fontSize
        ? interpolateNum(layer.properties.fontSize, frame) : d.fontSize
      const fill = layer.properties.fillColor
        ? interpolateStr(layer.properties.fillColor, frame) : '#ffffff'
      ctx.font         = `${d.fontWeight} ${fontSize}px "${d.fontFamily}", sans-serif`
      ctx.fillStyle    = fill
      ctx.textAlign    = d.textAlign as CanvasTextAlign
      ctx.textBaseline = 'top'
      ctx.fillText(d.content, 0, 0)
    } else if (d.type === 'paint') {
      // Frame-by-frame cel: draw the most recent frame image at or before `frame`
      // (hold exposure), so a drawing stays on screen until the next one.
      const keys = Object.keys(d.frames).map(Number).filter(n => n <= frame)
      if (!keys.length) return
      const best = Math.max(...keys)
      const src = d.frames[String(best)]
      if (!src) return
      let img = this.imgCache.get(src)
      if (!img) {
        img = new Image()
        img.onload = () => this.imgCache.set(src, img!)
        const el = img
        void signedUrl(src).then(u => { el.src = u }).catch(() => { /* image stays unloaded */ })
        this.imgCache.set(src, img)
      }
      if (img.complete && img.naturalWidth > 0) ctx.drawImage(img, 0, 0, d.width, d.height)
    } else if (d.type === 'image' || d.type === 'vector') {
      const src = (d as any).storagePath as string | undefined
      if (!src) return
      let img = this.imgCache.get(src)
      if (!img) {
        img = new Image()
        const el = img
        void signedUrl(src).then(u => { el.src = u }).catch(() => { /* image stays unloaded */ })
        img.onload = () => this.imgCache.set(src, img!)
        this.imgCache.set(src, img)
      }
      if (img.complete && img.naturalWidth > 0) {
        ctx.drawImage(img, 0, 0, d.width, d.height)
      }
    }
  }
}

// ── Hit-testing & transforms on the scene (direct canvas editing) ────────
export function kfNum(prop: AnimProperty<number> | undefined, frame: number, def = 0): number {
  return prop ? interpolateNum(prop, frame) : def
}
export function kfLayerSize(layer: AnimLayer, frame: number): { w: number; h: number } {
  const d = layer.data as { type: string; width?: number; height?: number; content?: string; fontSize?: number }
  if (d.type === 'text') {
    const fs = kfNum(layer.properties.fontSize as AnimProperty<number> | undefined, frame, d.fontSize ?? 32)
    return { w: Math.max(20, (d.content?.length ?? 4) * fs * 0.55), h: fs * 1.25 }
  }
  return { w: d.width ?? 100, h: d.height ?? 100 }
}
// local (lx,ly) → world, suivant T(px,py)·R·S·T(-ax,-ay)
export function kfLocalToWorld(layer: AnimLayer, frame: number, lx: number, ly: number): { x: number; y: number } {
  const px = kfNum(layer.properties.positionX, frame), py = kfNum(layer.properties.positionY, frame)
  const rot = kfNum(layer.properties.rotation, frame) * Math.PI / 180
  const sx = kfNum(layer.properties.scaleX, frame, 1), sy = kfNum(layer.properties.scaleY, frame, 1)
  const ax = kfNum(layer.properties.anchorX, frame), ay = kfNum(layer.properties.anchorY, frame)
  let x = (lx - ax) * sx, y = (ly - ay) * sy
  const c = Math.cos(rot), s = Math.sin(rot)
  return { x: px + (c * x - s * y), y: py + (s * x + c * y) }
}
// world → local (inverse of the transform above)
export function kfWorldToLocal(layer: AnimLayer, frame: number, wx: number, wy: number): { x: number; y: number } {
  const px = kfNum(layer.properties.positionX, frame), py = kfNum(layer.properties.positionY, frame)
  const rot = kfNum(layer.properties.rotation, frame) * Math.PI / 180
  const sx = kfNum(layer.properties.scaleX, frame, 1) || 1e-6, sy = kfNum(layer.properties.scaleY, frame, 1) || 1e-6
  const ax = kfNum(layer.properties.anchorX, frame), ay = kfNum(layer.properties.anchorY, frame)
  let x = wx - px, y = wy - py
  const c = Math.cos(-rot), s = Math.sin(-rot)
  ;[x, y] = [c * x - s * y, s * x + c * y]
  return { x: x / sx + ax, y: y / sy + ay }
}
export function kfHitLayer(layer: AnimLayer, frame: number, wx: number, wy: number): boolean {
  const { w, h } = kfLayerSize(layer, frame)
  const p = kfWorldToLocal(layer, frame, wx, wy)
  return p.x >= 0 && p.x <= w && p.y >= 0 && p.y <= h
}

// Resize handles (8, in order nw,n,ne,e,se,s,sw,w) in
// local [0,0]-[w,h] coords, + the index of the opposite handle (resize anchor).
export const KF_OPPOSITE = [4, 5, 6, 7, 0, 1, 2, 3]
export function kfHandleLocals(w: number, h: number): [number, number][] {
  return [[0, 0], [w / 2, 0], [w, 0], [w, h / 2], [w, h], [w / 2, h], [0, h], [0, h / 2]]
}
export function kfHandleWorld(layer: AnimLayer, frame: number): { x: number; y: number }[] {
  const { w, h } = kfLayerSize(layer, frame)
  return kfHandleLocals(w, h).map(([lx, ly]) => kfLocalToWorld(layer, frame, lx, ly))
}
