import { type VideoMedia, type VideoClip, type TimelineData } from '../../api'
import { signedUrl } from '@kubuno/sdk'

export function frameToTime(frame: number, fps: number): string {
  const secs  = Math.floor(frame / fps)
  const frs   = frame % fps
  const m     = Math.floor(secs / 60)
  const s     = secs % 60
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}:${String(frs).padStart(2, '0')}`
}

// ── Video Preview Engine ──────────────────────────────────────────────────────

export interface FrameDecoder {
  seekToFrame(frame: number, fps: number): Promise<void>
  getVideoElement(): HTMLVideoElement | null
}

export class VideoElementDecoder implements FrameDecoder {
  private video: HTMLVideoElement

  constructor(src: string) {
    this.video = document.createElement('video')
    // The stream route is authenticated; the element cannot send a bearer, so sign the URL first.
    void signedUrl(src, { purpose: 'stream' }).then(u => { this.video.src = u }).catch(() => { /* video stays empty */ })
    this.video.preload = 'auto'
    this.video.crossOrigin = 'anonymous'
  }

  async seekToFrame(frame: number, fps: number) {
    const time = frame / fps
    if (Math.abs(this.video.currentTime - time) < 1 / fps) return
    this.video.currentTime = time
    await new Promise<void>((resolve) => {
      const handler = () => { this.video.removeEventListener('seeked', handler); resolve() }
      this.video.addEventListener('seeked', handler)
    })
  }

  getVideoElement() { return this.video }
}

// ── Track colors ──────────────────────────────────────────────────────────────

export const TRACK_COLORS: Record<string, string> = {
  video:    '#3b82f6',
  audio:    '#22c55e',
  fx:       '#a855f7',
  subtitle: '#f59e0b',
}

// ── Effects (based on canvas filters, applied to the program monitor) ──────
export const EFFECT_DEFS: Record<string, { css: (v: number) => string; def: number; min: number; max: number; step: number; labelKey: string }> = {
  brightness: { css: v => `brightness(${v})`,    def: 1,  min: 0, max: 3,   step: 0.05, labelKey: 'motion_fx_brightness' },
  contrast:   { css: v => `contrast(${v})`,      def: 1,  min: 0, max: 3,   step: 0.05, labelKey: 'motion_fx_contrast' },
  saturate:   { css: v => `saturate(${v})`,      def: 1,  min: 0, max: 3,   step: 0.05, labelKey: 'motion_fx_saturate' },
  grayscale:  { css: v => `grayscale(${v})`,     def: 1,  min: 0, max: 1,   step: 0.05, labelKey: 'motion_fx_grayscale' },
  sepia:      { css: v => `sepia(${v})`,         def: 1,  min: 0, max: 1,   step: 0.05, labelKey: 'motion_fx_sepia' },
  blur:       { css: v => `blur(${v}px)`,        def: 4,  min: 0, max: 20,  step: 0.5,  labelKey: 'motion_fx_blur' },
  hue:        { css: v => `hue-rotate(${v}deg)`, def: 90, min: 0, max: 360, step: 5,    labelKey: 'motion_fx_hue' },
}
export function clipFilterString(clip: VideoClip): string {
  return (clip.effects ?? [])
    .map(e => { const d = EFFECT_DEFS[e.type]; return d ? d.css(Number((e.params as { value?: number })?.value ?? d.def)) : '' })
    .filter(Boolean)
    .join(' ')
}

// Opacity multiplier from the clip's fade-in / fade-out ramps (0..1).
export function clipFadeMul(clip: VideoClip, frame: number): number {
  let m = 1
  const fi = clip.fadeIn ?? 0, fo = clip.fadeOut ?? 0
  if (fi > 0 && frame < clip.startFrame + fi) m *= Math.max(0, (frame - clip.startFrame) / fi)
  if (fo > 0 && frame > clip.endFrame - fo)   m *= Math.max(0, (clip.endFrame - frame) / fo)
  return Math.max(0, Math.min(1, m))
}

// Draw a text/title clip onto the composition (centre-anchored, with offsets).
export function drawTextClip(
  ctx: CanvasRenderingContext2D, clip: VideoClip,
  width: number, height: number, scale: number, ox: number, oy: number, alpha: number,
) {
  const tx = clip.text!
  ctx.save()
  ctx.globalAlpha = Math.max(0, Math.min(1, alpha))
  const fs = (tx.fontSize || 48) * scale
  ctx.font = `${tx.italic ? 'italic ' : ''}${tx.bold ? 'bold ' : ''}${fs}px ${tx.fontFamily || 'sans-serif'}`
  ctx.textAlign = (tx.align || 'center') as CanvasTextAlign
  ctx.textBaseline = 'middle'
  const cx = ox + width * scale / 2 + (tx.x || 0) * scale
  const cy = oy + height * scale / 2 + (tx.y || 0) * scale
  const lines = (tx.content || '').split('\n')
  const lh = fs * 1.2
  if (tx.background) {
    let maxW = 0
    for (const ln of lines) maxW = Math.max(maxW, ctx.measureText(ln).width)
    const padX = fs * 0.4, padY = fs * 0.25, bw = maxW + padX * 2, bh = lines.length * lh + padY * 2
    const bx = tx.align === 'left' ? cx - padX : tx.align === 'right' ? cx - bw + padX : cx - bw / 2
    ctx.fillStyle = tx.background
    ctx.fillRect(bx, cy - bh / 2, bw, bh)
  }
  lines.forEach((ln, i) => {
    const ly = cy + (i - (lines.length - 1) / 2) * lh
    if (tx.strokeWidth && tx.strokeWidth > 0) {
      ctx.lineWidth = tx.strokeWidth * scale
      ctx.strokeStyle = tx.strokeColor || '#000000'
      ctx.lineJoin = 'round'
      ctx.strokeText(ln, cx, ly)
    }
    ctx.fillStyle = tx.color || '#ffffff'
    ctx.fillText(ln, cx, ly)
  })
  ctx.restore()
}

// Composite one frame of the timeline into `ctx`. Shared by the live preview (which
// passes its display scale/offset) and the exporter (scale 1, offset 0, full res).
// `getVid` resolves a media id to a ready <video> element (or null).
export function paintFrame(
  ctx: CanvasRenderingContext2D, frame: number,
  width: number, height: number, scale: number, ox: number, oy: number,
  timeline: TimelineData, media: VideoMedia[], getVid: (mediaId: string) => HTMLVideoElement | null,
) {
  for (const track of timeline.tracks) {
    if (track.type !== 'video' && track.type !== 'subtitle') continue
    for (const clip of track.clips) {
      if (frame < clip.startFrame || frame > clip.endFrame) continue
      const fade = clipFadeMul(clip, frame)
      const baseAlpha = (clip.transform?.opacity ?? 100) / 100
      if (clip.text) { drawTextClip(ctx, clip, width, height, scale, ox, oy, baseAlpha * fade); continue }
      if (!media.find(m => m.id === clip.mediaId)) continue
      const vid = getVid(clip.mediaId)
      if (!vid || vid.readyState < 2) continue
      const tf = clip.transform, filt = clipFilterString(clip)
      ctx.save()
      if (filt) ctx.filter = filt
      ctx.globalAlpha = Math.max(0, Math.min(1, baseAlpha * fade))
      ctx.globalCompositeOperation = (tf?.blend as GlobalCompositeOperation) || 'source-over'
      ctx.translate(ox + width * scale / 2 + (tf?.x ?? 0) * scale, oy + height * scale / 2 + (tf?.y ?? 0) * scale)
      ctx.rotate(((tf?.rotation ?? 0) * Math.PI) / 180)
      const s = tf?.scale ?? 1
      ctx.scale(s, s)
      ctx.drawImage(vid, -width * scale / 2, -height * scale / 2, width * scale, height * scale)
      ctx.restore()
    }
  }
}

// ── Clip Block Component ──────────────────────────────────────────────────────
