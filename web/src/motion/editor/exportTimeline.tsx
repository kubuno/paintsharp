import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Download } from 'lucide-react'
import { motionApi, type VideoProject, type VideoMedia, type TimelineData } from '../../api'
import { signedUrl } from '@kubuno/sdk'
import { Muxer, ArrayBufferTarget } from 'mp4-muxer'
import { Button } from '@ui'
import { frameToTime, clipFadeMul, paintFrame } from './media'


// Pick the best webm codec the browser's MediaRecorder actually supports.
export function pickExportMime(): string {
  const cands = ['video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/webm;codecs=h264,opus', 'video/webm']
  for (const c of cands) { if (typeof MediaRecorder !== 'undefined' && MediaRecorder.isTypeSupported(c)) return c }
  return 'video/webm'
}

// Render the whole timeline to a real video file, entirely in the browser. The
// composition is drawn frame-by-frame onto a full-resolution offscreen canvas
// (`captureStream` feeds the browser's hardware-accelerated encoder) while every
// clip's audio is mixed through WebAudio - so the export carries picture AND sound.
export async function exportTimeline(
  project: VideoProject, timeline: TimelineData, media: VideoMedia[],
  onProgress: (p: number) => void,
): Promise<void> {
  const { width, height, fps, duration_frames } = project.composition
  const rc = document.createElement('canvas'); rc.width = width; rc.height = height
  const rctx = rc.getContext('2d', { alpha: false })!

  const audioCtx = new (window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext)()
  const dest = audioCtx.createMediaStreamDestination()
  // Silence keep-alive: a constant 0-gain source so the mixed audio track always
  // delivers samples. Without it an idle track stalls the muxer and the recording
  // comes out empty (and clips' audio still mixes in on top of this silence).
  const silence = audioCtx.createConstantSource()
  const silenceGain = audioCtx.createGain(); silenceGain.gain.value = 0
  silence.connect(silenceGain); silenceGain.connect(dest); silence.start()
  const vids = new Map<string, HTMLVideoElement>()
  const gains = new Map<string, GainNode>()
  const ensureVid = (mid: string): HTMLVideoElement => {
    let v = vids.get(mid)
    if (!v) {
      v = document.createElement('video')
      const el = v
      void signedUrl(motionApi.getMediaStreamUrl(project.id, mid), { purpose: 'stream' }).then(u => { el.src = u }).catch(() => { /* video stays empty */ })
      v.crossOrigin = 'anonymous'; v.preload = 'auto'
      vids.set(mid, v)
      try {
        const node = audioCtx.createMediaElementSource(v)
        const g = audioCtx.createGain(); g.gain.value = 0
        node.connect(g); g.connect(dest); gains.set(mid, g)
      } catch { /* media without an audio track */ }
    }
    return v
  }

  // Preload every referenced clip so the first frames aren't blank.
  const used = new Set<string>()
  for (const tr of timeline.tracks) for (const c of tr.clips) if (c.mediaId && media.find(m => m.id === c.mediaId)) used.add(c.mediaId)
  await Promise.all([...used].map(mid => new Promise<void>(res => {
    const v = ensureVid(mid)
    if (v.readyState >= 2) return res()
    const ok = () => { cleanup(); res() }
    const cleanup = () => { v.removeEventListener('loadeddata', ok); v.removeEventListener('error', ok) }
    v.addEventListener('loadeddata', ok); v.addEventListener('error', ok); v.load()
    setTimeout(ok, 8000) // never hang on a stuck media
  })))

  const stream = rc.captureStream(fps)
  const at = dest.stream.getAudioTracks()[0]
  if (at) stream.addTrack(at)
  const mime = pickExportMime()
  const rec = new MediaRecorder(stream, { mimeType: mime, videoBitsPerSecond: 12_000_000, audioBitsPerSecond: 192_000 })
  const chunks: BlobPart[] = []
  rec.ondataavailable = e => { if (e.data && e.data.size) chunks.push(e.data) }
  const stopped = new Promise<Blob>(res => { rec.onstop = () => res(new Blob(chunks, { type: mime })) })

  if (audioCtx.state === 'suspended') { try { await audioCtx.resume() } catch { /* */ } }
  rec.start(120)
  const t0 = performance.now()

  await new Promise<void>(resolve => {
    const tick = (ts: number) => {
      let frame = Math.floor(((ts - t0) / 1000) * fps)
      const done = frame >= duration_frames
      if (done) frame = duration_frames
      // Sync media playback + per-clip audio gain (with fades).
      const active = new Set<string>()
      for (const tr of timeline.tracks) {
        if (tr.type !== 'video' && tr.type !== 'audio') continue
        for (const c of tr.clips) {
          if (frame < c.startFrame || frame >= c.endFrame || !c.mediaId) continue
          if (!media.find(m => m.id === c.mediaId)) continue
          active.add(c.mediaId)
          const v = ensureVid(c.mediaId)
          const srcTime = (c.inPoint + (frame - c.startFrame)) / fps
          if (Math.abs(v.currentTime - srcTime) > 0.3) { try { v.currentTime = srcTime } catch { /* */ } }
          v.playbackRate = c.speed > 0 ? c.speed : 1
          if (v.paused && !done) v.play().catch(() => { /* */ })
          const g = gains.get(c.mediaId)
          if (g) g.gain.value = tr.muted ? 0 : Math.max(0, Math.min(1, c.volume ?? 1)) * clipFadeMul(c, frame)
        }
      }
      for (const [mid, v] of vids) if (!active.has(mid)) { if (!v.paused) v.pause(); const g = gains.get(mid); if (g) g.gain.value = 0 }

      rctx.fillStyle = '#000'; rctx.fillRect(0, 0, width, height)
      paintFrame(rctx, frame, width, height, 1, 0, 0, timeline, media, ensureVid)
      onProgress(Math.min(1, frame / Math.max(1, duration_frames)))
      if (done) { resolve(); return }
      requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
  })

  await new Promise(r => setTimeout(r, 250)) // flush the encoder tail
  rec.stop()
  for (const [, v] of vids) v.pause()
  const blob = await stopped
  try { silence.stop() } catch { /* */ }
  try { await audioCtx.close() } catch { /* */ }

  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = `${(project.title || 'video').replace(/[/\\?%*:|"<>]/g, '-')}.webm`
  document.body.appendChild(a); a.click(); a.remove()
  setTimeout(() => URL.revokeObjectURL(url), 6000)
}

export function downloadBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url; a.download = name
  document.body.appendChild(a); a.click(); a.remove()
  setTimeout(() => URL.revokeObjectURL(url), 6000)
}

export const webCodecsAvailable = () => typeof window !== 'undefined' && typeof (window as unknown as { VideoEncoder?: unknown }).VideoEncoder !== 'undefined'

// Mix every clip's audio offline into a single stereo buffer, honouring per-clip
// volume, speed, track mute and the fade-in/out ramps. Returns null if there is no
// decodable audio in the timeline.
export async function renderAudioMix(project: VideoProject, timeline: TimelineData, media: VideoMedia[], totalSec: number): Promise<AudioBuffer | null> {
  const fps = project.composition.fps
  const sr = 48000
  const oac = new OfflineAudioContext(2, Math.max(1, Math.ceil(totalSec * sr)), sr)
  const decoded = new Map<string, AudioBuffer>()
  const used = new Set<string>()
  for (const tr of timeline.tracks) for (const c of tr.clips) if (c.mediaId && media.find(m => m.id === c.mediaId)) used.add(c.mediaId)
  await Promise.all([...used].map(async mid => {
    try {
      const buf = await fetch(await signedUrl(motionApi.getMediaStreamUrl(project.id, mid), { purpose: 'stream' })).then(r => r.arrayBuffer())
      decoded.set(mid, await oac.decodeAudioData(buf))
    } catch { /* no audio track / undecodable */ }
  }))
  let any = false
  for (const tr of timeline.tracks) {
    if (tr.type !== 'video' && tr.type !== 'audio') continue
    for (const c of tr.clips) {
      const ab = c.mediaId ? decoded.get(c.mediaId) : undefined
      if (!ab) continue
      any = true
      const src = oac.createBufferSource(); src.buffer = ab; src.playbackRate.value = c.speed > 0 ? c.speed : 1
      const g = oac.createGain()
      const startSec = c.startFrame / fps, durSec = (c.endFrame - c.startFrame) / fps, offset = c.inPoint / fps
      const vol = tr.muted ? 0 : Math.max(0, Math.min(1, c.volume ?? 1))
      const fi = (c.fadeIn ?? 0) / fps, fo = (c.fadeOut ?? 0) / fps
      g.gain.setValueAtTime(fi > 0 ? 0 : vol, startSec)
      if (fi > 0) g.gain.linearRampToValueAtTime(vol, startSec + Math.min(fi, durSec))
      if (fo > 0) { g.gain.setValueAtTime(vol, Math.max(startSec, startSec + durSec - fo)); g.gain.linearRampToValueAtTime(0, startSec + durSec) }
      src.connect(g); g.connect(oac.destination)
      try { src.start(startSec, offset, durSec) } catch { /* out of range */ }
    }
  }
  if (!any) return null
  return oac.startRendering()
}

// Frame-accurate MP4 export via WebCodecs (H.264 video + Opus audio). Unlike the
// MediaRecorder path this is NOT real-time: each frame is rendered and encoded as
// fast as the machine allows, with source videos seeked to the exact frame.
export async function exportTimelineMp4(
  project: VideoProject, timeline: TimelineData, media: VideoMedia[], onProgress: (p: number) => void,
): Promise<void> {
  const { width, height, fps, duration_frames } = project.composition
  const VEnc = (window as unknown as { VideoEncoder: typeof VideoEncoder }).VideoEncoder
  const AEnc = (window as unknown as { AudioEncoder: typeof AudioEncoder }).AudioEncoder

  const audioBuffer = await renderAudioMix(project, timeline, media, duration_frames / fps).catch(() => null)

  const muxer = new Muxer({
    target: new ArrayBufferTarget(),
    video: { codec: 'avc', width, height, frameRate: fps },
    audio: audioBuffer ? { codec: 'opus', numberOfChannels: 2, sampleRate: 48000 } : undefined,
    fastStart: 'in-memory',
  })

  const venc = new VEnc({
    output: (chunk, meta) => muxer.addVideoChunk(chunk, meta as Parameters<typeof muxer.addVideoChunk>[1]),
    error: (e: DOMException) => { throw e },
  })
  venc.configure({ codec: 'avc1.4D401F', width, height, bitrate: 10_000_000, framerate: fps })

  const rc = document.createElement('canvas'); rc.width = width; rc.height = height
  const rctx = rc.getContext('2d', { alpha: false })!
  const vids = new Map<string, HTMLVideoElement>()
  const ensureVid = (mid: string): HTMLVideoElement => {
    let v = vids.get(mid)
    if (!v) { v = document.createElement('video'); const el = v; void signedUrl(motionApi.getMediaStreamUrl(project.id, mid), { purpose: 'stream' }).then(u => { el.src = u }).catch(() => { /* video stays empty */ }); v.crossOrigin = 'anonymous'; v.muted = true; v.preload = 'auto'; vids.set(mid, v) }
    return v
  }
  // Preload video media.
  const usedVid = new Set<string>()
  for (const tr of timeline.tracks) if (tr.type === 'video') for (const c of tr.clips) if (c.mediaId && media.find(m => m.id === c.mediaId)) usedVid.add(c.mediaId)
  await Promise.all([...usedVid].map(mid => new Promise<void>(res => {
    const v = ensureVid(mid); if (v.readyState >= 2) return res()
    const ok = () => res(); v.addEventListener('loadeddata', ok, { once: true }); v.addEventListener('error', ok, { once: true }); v.load(); setTimeout(ok, 8000)
  })))
  const seekVid = (v: HTMLVideoElement, time: number) => new Promise<void>(res => {
    if (v.readyState >= 2 && Math.abs(v.currentTime - time) < 1e-3) return res()
    const ok = () => { v.removeEventListener('seeked', ok); res() }
    v.addEventListener('seeked', ok); try { v.currentTime = time } catch { res() }
    setTimeout(ok, 400)
  })

  const vShare = audioBuffer ? 0.85 : 1
  for (let frame = 0; frame < duration_frames; frame++) {
    for (const tr of timeline.tracks) {
      if (tr.type !== 'video') continue
      for (const c of tr.clips) {
        if (frame < c.startFrame || frame > c.endFrame || !c.mediaId || !media.find(m => m.id === c.mediaId)) continue
        await seekVid(ensureVid(c.mediaId), (c.inPoint + (frame - c.startFrame)) / fps)
      }
    }
    rctx.fillStyle = '#000'; rctx.fillRect(0, 0, width, height)
    paintFrame(rctx, frame, width, height, 1, 0, 0, timeline, media, ensureVid)
    const vf = new VideoFrame(rc, { timestamp: Math.round((frame * 1e6) / fps), duration: Math.round(1e6 / fps) })
    venc.encode(vf, { keyFrame: frame % (fps * 2) === 0 })
    vf.close()
    if (venc.encodeQueueSize > 6) await new Promise(r => setTimeout(r, 0))
    onProgress((frame / Math.max(1, duration_frames)) * vShare)
  }
  await venc.flush(); venc.close()

  if (audioBuffer) {
    const aenc = new AEnc({
      output: (chunk, meta) => muxer.addAudioChunk(chunk, meta as Parameters<typeof muxer.addAudioChunk>[1]),
      error: (e: DOMException) => { throw e },
    })
    aenc.configure({ codec: 'opus', sampleRate: 48000, numberOfChannels: 2, bitrate: 160_000 })
    const total = audioBuffer.length
    const L = audioBuffer.getChannelData(0)
    const R = audioBuffer.numberOfChannels > 1 ? audioBuffer.getChannelData(1) : L
    const block = 4096
    for (let off = 0; off < total; off += block) {
      const n = Math.min(block, total - off)
      const inter = new Float32Array(n * 2)
      for (let i = 0; i < n; i++) { inter[i * 2] = L[off + i]; inter[i * 2 + 1] = R[off + i] }
      const ad = new AudioData({ format: 'f32', sampleRate: 48000, numberOfFrames: n, numberOfChannels: 2, timestamp: Math.round((off / 48000) * 1e6), data: inter })
      aenc.encode(ad); ad.close()
      onProgress(0.85 + (off / total) * 0.15)
    }
    await aenc.flush(); aenc.close()
  }

  muxer.finalize()
  for (const [, v] of vids) v.pause()
  const blob = new Blob([(muxer.target as ArrayBufferTarget).buffer], { type: 'video/mp4' })
  downloadBlob(blob, `${(project.title || 'video').replace(/[/\\?%*:|"<>]/g, '-')}.mp4`)
}

export function ExportModal({ project, timeline, media, onClose }: {
  project: VideoProject; timeline: TimelineData | null; media: VideoMedia[] | undefined; onClose: () => void
}) {
  const { t } = useTranslation('paintsharp')
  const [progress, setProgress] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  const canMp4 = webCodecsAvailable()
  const canWebm = typeof MediaRecorder !== 'undefined' && typeof HTMLCanvasElement.prototype.captureStream === 'function'
  const [format, setFormat] = useState<'mp4' | 'webm'>(canMp4 ? 'mp4' : 'webm')
  const supported = canMp4 || canWebm

  const start = async () => {
    if (!timeline) return
    setError(null); setProgress(0)
    try {
      if (format === 'mp4') await exportTimelineMp4(project, timeline, media ?? [], setProgress)
      else await exportTimeline(project, timeline, media ?? [], setProgress)
      setProgress(1)
      setTimeout(onClose, 600)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setProgress(null)
    }
  }

  const exporting = progress !== null

  return (
    <div className="fixed inset-0 bg-black/60 z-50 flex items-center justify-center" onClick={exporting ? undefined : onClose}>
      <div className="bg-surface-0 rounded-xl border border-border shadow-xl w-96 p-6" onClick={(e) => e.stopPropagation()}>
        <h2 className="text-base font-semibold text-text-primary mb-4">{t('motion_export_title')}</h2>

        <div className="space-y-3 mb-6">
          <div>
            <p className="text-xs text-text-secondary mb-1">{t('motion_export_format')}</p>
            <div className="flex gap-2">
              <button onClick={() => setFormat('mp4')} disabled={!canMp4 || exporting}
                      className="flex-1 px-2 py-1.5 rounded-lg text-xs font-medium border transition-colors disabled:opacity-40"
                      style={{ borderColor: format === 'mp4' ? 'var(--color-primary,#1a73e8)' : '#333', background: format === 'mp4' ? 'rgba(26,115,232,.15)' : 'transparent', color: '#e0e0e0' }}>
                MP4 · H.264 {t('motion_export_fast', { defaultValue: '(rapide)' })}
              </button>
              <button onClick={() => setFormat('webm')} disabled={!canWebm || exporting}
                      className="flex-1 px-2 py-1.5 rounded-lg text-xs font-medium border transition-colors disabled:opacity-40"
                      style={{ borderColor: format === 'webm' ? 'var(--color-primary,#1a73e8)' : '#333', background: format === 'webm' ? 'rgba(26,115,232,.15)' : 'transparent', color: '#e0e0e0' }}>
                WebM · VP9
              </button>
            </div>
          </div>
          <div>
            <p className="text-xs text-text-secondary mb-1">{t('motion_export_resolution')}</p>
            <p className="text-sm text-text-primary font-medium">
              {project.composition.width}×{project.composition.height} @ {project.composition.fps} fps
            </p>
          </div>
          <div>
            <p className="text-xs text-text-secondary mb-1">{t('motion_export_duration')}</p>
            <p className="text-sm text-text-primary font-medium">
              {frameToTime(project.composition.duration_frames, project.composition.fps)}
            </p>
          </div>
        </div>

        {exporting && (
          <div className="mb-4">
            <div className="h-2 rounded-full bg-surface-2 overflow-hidden">
              <div className="h-full bg-primary transition-[width] duration-100" style={{ width: `${Math.round((progress ?? 0) * 100)}%` }} />
            </div>
            <p className="text-xs text-text-secondary mt-1">{t('motion_export_rendering')} {Math.round((progress ?? 0) * 100)}%</p>
          </div>
        )}
        {error && <div className="mb-4 p-3 rounded-lg bg-danger-light text-sm text-danger">{error}</div>}
        {!supported && <div className="mb-4 p-3 rounded-lg bg-surface-2 text-sm text-text-secondary">{t('motion_export_unsupported')}</div>}

        <div className="flex gap-3 justify-end">
          <Button variant="ghost" onClick={onClose} disabled={exporting}>{t('common_cancel')}</Button>
          <Button icon={<Download size={14} />} onClick={start} loading={exporting} disabled={!supported || !timeline}>
            {t('motion_export_start')}
          </Button>
        </div>
      </div>
    </div>
  )
}
