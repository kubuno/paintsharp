import { useState, useRef, useEffect, useCallback } from 'react'
import { useTranslation } from 'react-i18next'
import { useParams, useNavigate } from 'react-router-dom'
import { uid } from '../shared/uid'
import { useDebouncedAutosave } from '../shared/useAutosave'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import {
  Play, Pause, SkipBack, SkipForward, ChevronLeft, Film, Volume2, Plus, Trash2, Download, Upload,
  ZoomIn, ZoomOut, ChevronRight, Scissors, Wand2, Undo2, Redo2, Type,
} from 'lucide-react'
import {
  motionApi, type VideoProject, type VideoMedia, type VideoTrack, type VideoClip,
  type TimelineData,
} from '../api'
import { api } from '@kubuno/sdk'
import { useFilesDialogStore } from '@kubuno/drive'
import { Button, RangeSlider } from '@ui'
import { C as SHELL_C, EditorShell, DockArea, paintsharpMenus, useContextMenu, type CtxItem } from '../ui'
import { ExportModal } from './editor/exportTimeline'
import { TimelineRuler, TrackRow } from './editor/timelineParts'
import { frameToTime, FrameDecoder, VideoElementDecoder, EFFECT_DEFS, paintFrame } from './editor/media'

const C = SHELL_C   // shared Paintsharp palette for the editor chrome

// ── Utilities ─────────────────────────────────────────────────────────────────



// ── Main Editor ───────────────────────────────────────────────────────────────

export default function MotionEditorPage() {
  const { t } = useTranslation('paintsharp')
  const { id } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const qc       = useQueryClient()

  const [isPlaying,     setIsPlaying]     = useState(false)
  const [currentFrame,  setCurrentFrame]  = useState(0)
  const [pxPerFrame,    setPxPerFrame]    = useState(2)
  const [scrollLeft,    setScrollLeft]    = useState(0)
  const [selectedClip,  setSelectedClip]  = useState<string | null>(null)
  const [showExport,    setShowExport]    = useState(false)
  const [isSaving,      setIsSaving]      = useState(false)
  // Program monitor zoom / pan (Layer-style).
  const [viewZoom, setViewZoom] = useState(1)
  const [viewPan,  setViewPan]  = useState({ x: 0, y: 0 })
  const zoomRef = useRef(1)
  const previewWrapRef = useRef<HTMLDivElement>(null)
  const panDragRef = useRef<{ x: number; y: number; px: number; py: number } | null>(null)

  const previewCanvasRef = useRef<HTMLCanvasElement>(null)
  const timelineRef      = useRef<HTMLDivElement>(null)
  const rafRef           = useRef<number | undefined>(undefined)
  const lastTimeRef      = useRef<number>(0)
  const decodersRef      = useRef<Map<string, FrameDecoder>>(new Map())
  // "Live" refs → drive playback/rendering without stale closures.
  const frameRef    = useRef(0)
  const tlDataRef   = useRef<TimelineData | null>(null)
  const mediaRef    = useRef<VideoMedia[] | undefined>(undefined)
  const projectRef  = useRef<VideoProject | undefined>(undefined)

  const { data: project, isLoading } = useQuery({
    queryKey: ['motion-project', id],
    queryFn:  () => motionApi.getProject(id!).then(r => r.data),
    enabled:  !!id,
  })

  // ── Editable title (standard WorkspaceShell) - synced from the project ────
  // NB: video projects have no `is_starred` field (model/API without favourites)
  // → no star for Motion (unlike Layer/Apex/Vertex).
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (project?.title != null) setTitleDraft(project.title) }, [project?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => motionApi.updateProject(id!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['motion-project', id] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => motionApi.trashProject(id!),
    onSuccess: () => { navigate('/paintsharp/motion') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== project?.title) renameMut.mutate(v)
    else if (!v && project?.title) setTitleDraft(project.title)
  }

  const { data: media } = useQuery({
    queryKey: ['motion-media', id],
    queryFn:  () => motionApi.listMedia(id!).then(r => r.data.media),
    enabled:  !!id,
  })

  const [timeline, setTimeline] = useState<TimelineData | null>(null)

  useEffect(() => {
    if (project && !timeline) {
      setTimeline(project.timeline_data)
    }
  }, [project, timeline])

  // Keeps the live refs up to date for the playback loop.
  useEffect(() => { frameRef.current = currentFrame }, [currentFrame])
  useEffect(() => { tlDataRef.current = timeline }, [timeline])
  useEffect(() => { mediaRef.current = media }, [media])
  useEffect(() => { projectRef.current = project }, [project])
  useEffect(() => { zoomRef.current = viewZoom }, [viewZoom])

  // Cursor-centred zoom + monitor panning.
  const resetView = useCallback(() => { setViewZoom(1); setViewPan({ x: 0, y: 0 }) }, [])
  const zoomAt = useCallback((factor: number, clientX?: number, clientY?: number) => {
    const cont = previewWrapRef.current; if (!cont) return
    const r = cont.getBoundingClientRect()
    const cx = clientX ?? r.left + r.width / 2, cy = clientY ?? r.top + r.height / 2
    const nz = Math.max(0.2, Math.min(8, zoomRef.current * factor)); const k = nz / zoomRef.current
    setViewZoom(nz)
    setViewPan(p => ({ x: k * p.x + (1 - k) * (cx - (r.left + r.width / 2)), y: k * p.y + (1 - k) * (cy - (r.top + r.height / 2)) }))
  }, [])
  useEffect(() => {
    const cont = previewWrapRef.current; if (!cont) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      if (e.ctrlKey || e.metaKey) zoomAt(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX, e.clientY)
      else setViewPan(p => ({ x: p.x - e.deltaX, y: p.y - e.deltaY }))
    }
    cont.addEventListener('wheel', onWheel, { passive: false })
    return () => cont.removeEventListener('wheel', onWheel)
  }, [zoomAt])

  const saveTimelineMut = useMutation({
    mutationFn: (data: TimelineData) => motionApi.saveTimeline(id!, data),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['motion-project', id] })
      setIsSaving(false)
    },
  })

  // Autosave (debounce + flush on unmount/close).
  useDebouncedAutosave(timeline, !!id && !!timeline, (d) => { if (d) saveTimelineMut.mutate(d) })

  const handleSave = useCallback(() => {
    if (!timeline) return
    setIsSaving(true)
    saveTimelineMut.mutate(timeline)
  }, [timeline, saveTimelineMut])

  // <video> element (playback + audio) for a given media.
  const decoderFor = useCallback((mediaId: string): HTMLVideoElement | null => {
    const project = projectRef.current; if (!project) return null
    let d = decodersRef.current.get(mediaId)
    if (!d) { d = new VideoElementDecoder(motionApi.getMediaStreamUrl(project.id, mediaId)); decodersRef.current.set(mediaId, d) }
    return d.getVideoElement()
  }, [])

  // Draws the current frame (synchronous: draws the <video>'s current image,
  // without a per-frame seek that froze the preview).
  const drawCanvas = useCallback(() => {
    const canvas = previewCanvasRef.current
    const project = projectRef.current, media = mediaRef.current, timeline = tlDataRef.current
    if (!canvas || !project) return
    const ctx = canvas.getContext('2d'); if (!ctx) return
    const { width, height } = project.composition
    const dpr = window.devicePixelRatio || 1
    canvas.width = canvas.offsetWidth * dpr; canvas.height = canvas.offsetHeight * dpr
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    const cw = canvas.offsetWidth, ch = canvas.offsetHeight
    const scale = Math.min(cw / width, ch / height)
    const ox = (cw - width * scale) / 2, oy = (ch - height * scale) / 2
    ctx.fillStyle = '#000'; ctx.fillRect(0, 0, cw, ch)
    if (!timeline || !media) return
    const frame = Math.floor(frameRef.current)
    paintFrame(ctx, frame, width, height, scale, ox, oy, timeline, media, decoderFor)
  }, [decoderFor])

  // Syncs the media elements (video + audio) with the playhead:
  // sets currentTime, sets the volume, plays/pauses according to the state.
  const syncMedia = useCallback((frame: number, playing: boolean) => {
    const project = projectRef.current, media = mediaRef.current, timeline = tlDataRef.current
    if (!project || !media || !timeline) return
    const fps = project.composition.fps
    const active = new Set<string>()
    for (const track of timeline.tracks) {
      if (track.type !== 'video' && track.type !== 'audio') continue
      for (const clip of track.clips) {
        if (frame < clip.startFrame || frame >= clip.endFrame) continue
        if (!media.find(m => m.id === clip.mediaId)) continue
        active.add(clip.mediaId)
        const vid = decoderFor(clip.mediaId); if (!vid) continue
        const srcTime = (clip.inPoint + (frame - clip.startFrame)) / fps
        vid.volume = track.muted ? 0 : Math.max(0, Math.min(1, clip.volume ?? 1))
        vid.playbackRate = clip.speed && clip.speed > 0 ? clip.speed : 1
        if (playing) {
          if (Math.abs(vid.currentTime - srcTime) > 0.35) { try { vid.currentTime = srcTime } catch { /* not seekable yet */ } }
          if (vid.paused) vid.play().catch(() => { /* autoplay refused - user gesture required */ })
        } else {
          if (!vid.paused) vid.pause()
          if (Math.abs(vid.currentTime - srcTime) > 1 / fps) { try { vid.currentTime = srcTime } catch { /* */ } }
        }
      }
    }
    // Pauses the inactive media.
    for (const [mid, d] of decodersRef.current) {
      if (!active.has(mid)) { const v = d.getVideoElement(); if (v && !v.paused) v.pause() }
    }
  }, [decoderFor])

  // Playback loop: advances the clock, syncs the media, draws.
  useEffect(() => {
    if (!isPlaying || !project) return
    const fps = project.composition.fps
    const maxFrame = project.composition.duration_frames
    const tick = (ts: number) => {
      const elapsed = ts - (lastTimeRef.current || ts)
      lastTimeRef.current = ts
      let nf = 0, stop = false
      setCurrentFrame(f => { nf = f + (elapsed * fps) / 1000; if (nf >= maxFrame) { nf = maxFrame; stop = true } return nf })
      syncMedia(Math.floor(nf), !stop)
      drawCanvas()
      if (stop) { setIsPlaying(false); return }
      rafRef.current = requestAnimationFrame(tick)
    }
    lastTimeRef.current = 0
    rafRef.current = requestAnimationFrame(tick)
    return () => { if (rafRef.current) cancelAnimationFrame(rafRef.current); syncMedia(Math.floor(frameRef.current), false) }
  }, [isPlaying, project, syncMedia, drawCanvas])

  // Scrubbing / pause: positions the media and redraws (after the seek).
  useEffect(() => {
    if (isPlaying) return
    syncMedia(Math.floor(currentFrame), false)
    drawCanvas()
    const r = requestAnimationFrame(drawCanvas)
    const t = setTimeout(drawCanvas, 140)
    return () => { cancelAnimationFrame(r); clearTimeout(t) }
  }, [currentFrame, isPlaying, timeline, media, project, syncMedia, drawCanvas])

  // Media import
  const fileInputRef = useRef<HTMLInputElement>(null)

  const handleImport = async (files: FileList) => {
    if (!id || files.length === 0) return
    for (let i = 0; i < files.length; i++) {
      const formData = new FormData()
      formData.append('file', files[i])
      try {
        await api.post(`/paintsharp/video-projects/${id}/media`, formData)
      } catch (e) {
        console.error('Import failed', e)
      }
    }
    qc.invalidateQueries({ queryKey: ['motion-media', id] })
  }

  const [importErr, setImportErr] = useState<string | null>(null)
  const handleImportFromFiles = async () => {
    const file = await useFilesDialogStore.getState().openFile({
      title: t('motion_import_dialog_title'),
      acceptMimes: ['video/*', 'audio/*'],
    })
    if (!file || !id) return
    setImportErr(null)
    try {
      // The file is already in Files: reference it server-side (IPC) instead
      // of downloading it and re-uploading from the browser.
      await motionApi.importMediaFromFile(id, file.id)
      qc.invalidateQueries({ queryKey: ['motion-media', id] })
    } catch (e) {
      console.error('Import from Files failed', e)
      setImportErr(t('motion_import_failed'))
    }
  }

  const addTrack = (type: VideoTrack['type']) => {
    if (!timeline) return
    const newTrack: VideoTrack = {
      id:     uid(),
      type,
      name:   type === 'video' ? t('motion_track_video') : type === 'audio' ? t('motion_track_audio') : type === 'fx' ? t('motion_track_fx') : t('motion_track_subtitle'),
      muted:  false,
      locked: false,
      height: 48,
      clips:  [],
    }
    setTimeline(t => t ? { ...t, tracks: [...t.tracks, newTrack] } : t)
  }

  // Add a text/title clip on a subtitle track (drawn above the video), starting at
  // the playhead and lasting 3 s by default.
  const addText = () => {
    const proj = projectRef.current; if (!proj) return
    const fps = proj.composition.fps
    const start = Math.floor(frameRef.current)
    const dur = fps * 3
    const clipId = uid()
    setTimeline(tl => {
      if (!tl) return tl
      const newClip: VideoClip = {
        id: clipId, mediaId: '', trackId: '', startFrame: start, endFrame: start + dur,
        inPoint: 0, outPoint: dur, speed: 1, volume: 1, effects: [],
        text: {
          content: t('motion_text_default', { defaultValue: 'Texte' }), fontSize: 72,
          fontFamily: 'sans-serif', color: '#ffffff', align: 'center', bold: true, italic: false,
          x: 0, y: 0, strokeColor: '#000000', strokeWidth: 5,
        },
      }
      // Reuse the last subtitle track if any, else create one (appended → on top).
      const subIdx = [...tl.tracks].map((tr, i) => ({ tr, i })).reverse().find(({ tr }) => tr.type === 'subtitle')?.i
      if (subIdx != null) {
        newClip.trackId = tl.tracks[subIdx].id
        const tracks = tl.tracks.map((tr, i) => i === subIdx ? { ...tr, clips: [...tr.clips, newClip] } : tr)
        return { ...tl, tracks }
      }
      const track: VideoTrack = { id: uid(), type: 'subtitle', name: t('motion_track_subtitle'), muted: false, locked: false, height: 48, clips: [] }
      newClip.trackId = track.id
      return { ...tl, tracks: [...tl.tracks, { ...track, clips: [newClip] }] }
    })
    setSelectedClip(clipId)
  }

  // ── Undo / Redo (debounced timeline snapshots) ──────────────────────────────
  const histRef = useRef<{ past: string[]; future: string[]; last: string; suppress: boolean }>({ past: [], future: [], last: '', suppress: false })
  const [, setHistTick] = useState(0)
  useEffect(() => {
    if (!timeline) return
    const json = JSON.stringify(timeline)
    const h = histRef.current
    if (json === h.last) return
    if (h.suppress) { h.last = json; h.suppress = false; return }
    const handle = setTimeout(() => {
      if (h.last) { h.past.push(h.last); if (h.past.length > 80) h.past.shift() }
      h.future = []
      h.last = json
      setHistTick(v => v + 1)
    }, 450)
    return () => clearTimeout(handle)
  }, [timeline])
  const undo = useCallback(() => {
    const h = histRef.current
    if (!h.past.length) return
    h.future.push(h.last)
    const prev = h.past.pop()!
    h.last = prev; h.suppress = true
    setTimeline(JSON.parse(prev)); setHistTick(v => v + 1)
  }, [])
  const redo = useCallback(() => {
    const h = histRef.current
    if (!h.future.length) return
    h.past.push(h.last)
    const next = h.future.pop()!
    h.last = next; h.suppress = true
    setTimeline(JSON.parse(next)); setHistTick(v => v + 1)
  }, [])

  const deleteClip = (trackId: string, clipId: string) => {
    setTimeline(t => t ? {
      ...t,
      tracks: t.tracks.map(tr =>
        tr.id === trackId
          ? { ...tr, clips: tr.clips.filter(c => c.id !== clipId) }
          : tr
      ),
    } : t)
  }

  const updateClip = useCallback((clipId: string, patch: Partial<VideoClip>) => {
    setTimeline(tl => {
      if (!tl) return tl
      const next = { ...tl, tracks: tl.tracks.map(tr => ({ ...tr, clips: tr.clips.map(c => c.id === clipId ? { ...c, ...patch } : c) })) }
      saveTimelineMut.mutate(next)
      return next
    })
  }, [saveTimelineMut])

  // ── Clip effects (add / adjust / remove) ─────────────────────────
  const addEffect = useCallback((clipId: string, type: string) => {
    const d = EFFECT_DEFS[type]; if (!d) return
    setTimeline(tl => {
      if (!tl) return tl
      const next = { ...tl, tracks: tl.tracks.map(tr => ({ ...tr, clips: tr.clips.map(c =>
        c.id === clipId ? { ...c, effects: [...(c.effects ?? []), { type, params: { value: d.def } }] } : c) })) }
      saveTimelineMut.mutate(next)
      return next
    })
  }, [saveTimelineMut])
  const updateEffect = useCallback((clipId: string, idx: number, value: number) => {
    setTimeline(tl => tl && ({ ...tl, tracks: tl.tracks.map(tr => ({ ...tr, clips: tr.clips.map(c =>
      c.id === clipId ? { ...c, effects: c.effects.map((e, i) => i === idx ? { ...e, params: { ...e.params, value } } : e) } : c) })) }))
  }, [])
  const commitEffects = useCallback(() => { setTimeline(tl => { if (tl) saveTimelineMut.mutate(tl); return tl }) }, [saveTimelineMut])
  const removeEffect = useCallback((clipId: string, idx: number) => {
    setTimeline(tl => {
      if (!tl) return tl
      const next = { ...tl, tracks: tl.tracks.map(tr => ({ ...tr, clips: tr.clips.map(c =>
        c.id === clipId ? { ...c, effects: c.effects.filter((_, i) => i !== idx) } : c) })) }
      saveTimelineMut.mutate(next)
      return next
    })
  }, [saveTimelineMut])

  // ── Clip editing: move / trim by dragging ──────────────────
  const clipDrag = useRef<{ id: string; trackId: string; mode: 'move' | 'trim-l' | 'trim-r'; startX: number; s0: number; e0: number; in0: number; out0: number; moved: boolean } | null>(null)
  const onClipMouseDown = useCallback((e: React.MouseEvent, clip: VideoClip, mode: 'move' | 'trim-l' | 'trim-r') => {
    if (e.button !== 0) return
    e.preventDefault()
    clipDrag.current = { id: clip.id, trackId: clip.trackId, mode, startX: e.clientX, s0: clip.startFrame, e0: clip.endFrame, in0: clip.inPoint, out0: clip.outPoint, moved: false }
    const onMove = (ev: MouseEvent) => {
      const d = clipDrag.current; if (!d) return
      const df = Math.round((ev.clientX - d.startX) / pxPerFrame)
      if (df !== 0) d.moved = true
      setTimeline(tl => tl && ({ ...tl, tracks: tl.tracks.map(tr => tr.id !== d.trackId ? tr : ({
        ...tr, clips: tr.clips.map(c => {
          if (c.id !== d.id) return c
          if (d.mode === 'move')   { const ns = Math.max(0, d.s0 + df); return { ...c, startFrame: ns, endFrame: ns + (d.e0 - d.s0) } }
          if (d.mode === 'trim-l') { const ns = Math.min(Math.max(0, d.s0 + df), d.e0 - 1); return { ...c, startFrame: ns, inPoint: Math.max(0, d.in0 + (ns - d.s0)) } }
          const ne = Math.max(d.s0 + 1, d.e0 + df); return { ...c, endFrame: ne, outPoint: d.out0 + (ne - d.e0) }
        }),
      })) }))
    }
    const onUp = () => {
      window.removeEventListener('mousemove', onMove); window.removeEventListener('mouseup', onUp)
      const moved = clipDrag.current?.moved; clipDrag.current = null
      if (moved) setTimeline(tl => { if (tl) saveTimelineMut.mutate(tl); return tl })
    }
    window.addEventListener('mousemove', onMove); window.addEventListener('mouseup', onUp)
  }, [pxPerFrame, saveTimelineMut])

  // ── Split the selected clip at the playhead (S key) ────────────
  const splitAtPlayhead = useCallback(() => {
    if (!selectedClip) return
    const F = Math.round(currentFrame)
    setTimeline(tl => {
      if (!tl) return tl
      const next = { ...tl, tracks: tl.tracks.map(tr => {
        const idx = tr.clips.findIndex(c => c.id === selectedClip)
        if (idx < 0) return tr
        const c = tr.clips[idx]
        if (F <= c.startFrame || F >= c.endFrame) return tr
        const off = c.inPoint + (F - c.startFrame)
        const left:  VideoClip = { ...c, endFrame: F, outPoint: off }
        const right: VideoClip = { ...c, id: uid(), startFrame: F, inPoint: off }
        return { ...tr, clips: [...tr.clips.slice(0, idx), left, right, ...tr.clips.slice(idx + 1)] }
      }) }
      saveTimelineMut.mutate(next)
      return next
    })
  }, [selectedClip, currentFrame, saveTimelineMut])

  const duplicateClip = useCallback((clipId: string) => {
    setTimeline(tl => {
      if (!tl) return tl
      const next = { ...tl, tracks: tl.tracks.map(tr => {
        const c = tr.clips.find(cl => cl.id === clipId)
        if (!c) return tr
        const len = c.endFrame - c.startFrame
        const copy: VideoClip = { ...structuredClone(c), id: uid(), startFrame: c.endFrame, endFrame: c.endFrame + len }
        return { ...tr, clips: [...tr.clips, copy] }
      }) }
      saveTimelineMut.mutate(next)
      return next
    })
  }, [saveTimelineMut])

  // ── Context menu (right click on a clip) ───────────────────────────────
  const ctx = useContextMenu()
  // Crossfade this clip into the next one on its track: overlap them and ramp the
  // outgoing clip's fade-out against the incoming clip's fade-in (rendered by
  // paintFrame's fade logic → works live AND in both exporters).
  const addCrossfade = useCallback((clipId: string) => {
    setTimeline(tl => {
      if (!tl) return tl
      const fps = projectRef.current?.composition.fps ?? 25
      const tracks = tl.tracks.map(tr => {
        if (!tr.clips.some(c => c.id === clipId)) return tr
        const sorted = [...tr.clips].sort((a, b) => a.startFrame - b.startFrame)
        const idx = sorted.findIndex(c => c.id === clipId)
        const cur = sorted[idx], next = sorted[idx + 1]
        if (!next) return tr
        const dur = Math.max(2, Math.min(Math.round(fps * 0.6), cur.endFrame - cur.startFrame, next.endFrame - next.startFrame))
        const shift = next.startFrame - (cur.endFrame - dur)   // move `next` left to overlap by `dur`
        return { ...tr, clips: tr.clips.map(c =>
          c.id === cur.id  ? { ...c, fadeOut: dur } :
          c.id === next.id ? { ...c, startFrame: c.startFrame - shift, endFrame: c.endFrame - shift, fadeIn: dur } : c) }
      })
      return { ...tl, tracks }
    })
  }, [])
  const hasNextOnTrack = (clip: VideoClip): boolean => {
    const tr = tlDataRef.current?.tracks.find(t => t.clips.some(c => c.id === clip.id))
    return !!tr && tr.clips.some(c => c.startFrame > clip.startFrame)
  }

  const onClipContextMenu = useCallback((e: React.MouseEvent, clip: VideoClip) => {
    const tr = timeline?.tracks.find(t => t.clips.some(c => c.id === clip.id))
    const items: CtxItem[] = [
      { label: t('motion_split'),       onClick: splitAtPlayhead, shortcut: 'S' },
      { label: t('motion_duplicate'),   onClick: () => duplicateClip(clip.id) },
      ...(hasNextOnTrack(clip) ? [{ label: t('motion_transition', { defaultValue: 'Fondu enchaîné →' }), onClick: () => addCrossfade(clip.id) } as CtxItem] : []),
      'sep',
      ...(clip.transform ? [{ label: t('motion_tf_reset'), onClick: () => updateClip(clip.id, { transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 100, blend: 'source-over' } }) } as CtxItem] : []),
      ...(clip.effects?.length ? [{ label: t('motion_clear_effects'), onClick: () => updateClip(clip.id, { effects: [] }) } as CtxItem] : []),
      'sep',
      { label: t('motion_delete'), onClick: () => { if (tr) deleteClip(tr.id, clip.id); setSelectedClip(null) }, danger: true, shortcut: 'Suppr' },
    ]
    ctx.open(e, items)
  }, [ctx, t, timeline, splitAtPlayhead, duplicateClip, updateClip, addCrossfade]) // eslint-disable-line react-hooks/exhaustive-deps

  const fps        = project?.composition.fps ?? 25
  const maxFrame   = project?.composition.duration_frames ?? 750
  const currentMs  = frameToTime(Math.floor(currentFrame), fps)
  const totalMs    = frameToTime(maxFrame, fps)

  // ── Keyboard shortcuts (play / split / delete / frame step) ────────
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes((e.target as HTMLElement).tagName)) return
      const mod = e.ctrlKey || e.metaKey
      if (mod && e.key.toLowerCase() === 'z' && !e.shiftKey) { e.preventDefault(); undo(); return }
      if (mod && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) { e.preventDefault(); redo(); return }
      if (e.code === 'Space') { e.preventDefault(); setIsPlaying(p => !p) }
      else if (!mod && e.key.toLowerCase() === 's') { splitAtPlayhead() }
      else if (e.key === 'Delete' || e.key === 'Backspace') {
        if (selectedClip && timeline) {
          const tr = timeline.tracks.find(t => t.clips.some(c => c.id === selectedClip))
          if (tr) { deleteClip(tr.id, selectedClip); setSelectedClip(null) }
        }
      } else if (e.code === 'ArrowLeft')  { setCurrentFrame(f => Math.max(0, f - 1)) }
      else if (e.code === 'ArrowRight')   { setCurrentFrame(f => Math.min(maxFrame, f + 1)) }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [splitAtPlayhead, selectedClip, timeline, maxFrame, undo, redo])

  if (isLoading) {
    return (
      <div className="h-full flex items-center justify-center" style={{ background: '#0a0a0a' }}>
        <p className="text-sm text-gray-500">{t('common_loading')}</p>
      </div>
    )
  }

  if (!project || !timeline) {
    return (
      <div className="h-full flex items-center justify-center" style={{ background: '#0a0a0a' }}>
        <p className="text-sm text-gray-500">{t('motion_project_not_found')}</p>
      </div>
    )
  }

  const motionPanels = {
    media: { label: t('motion_media'), render: () => (
      <div className="flex flex-col h-full" style={{ background: '#0d0d0d' }}>
          <div className="flex items-center justify-between px-3 py-2 border-b"
               style={{ borderColor: '#1f2937' }}>
            <span className="text-xs font-medium text-gray-400">{t('motion_media')}</span>
            <div className="flex items-center gap-1">
              <button
                onClick={handleImportFromFiles}
                title={t('motion_import_from_files')}
                className="p-0.5 rounded hover:bg-white/10 transition-colors text-gray-500 hover:text-white"
              >
                <Film size={12} />
              </button>
              <button
                onClick={() => fileInputRef.current?.click()}
                title={t('motion_import_from_computer')}
                className="p-0.5 rounded hover:bg-white/10 transition-colors text-gray-500 hover:text-white"
              >
                <Upload size={12} />
              </button>
            </div>
            <input
              ref={fileInputRef}
              type="file"
              multiple
              accept="video/*,audio/*"
              className="hidden"
              onChange={(e) => e.target.files && handleImport(e.target.files)}
            />
          </div>
          {importErr && (
            <div className="px-3 py-1.5 text-[10px]" style={{ color: '#e84a4a', background: '#3a1a1a' }}>{importErr}</div>
          )}

          <div className="flex-1 overflow-y-auto p-2 space-y-1">
            {(media ?? []).map(m => (
              <div key={m.id}
                   className="flex items-center gap-2 p-2 rounded cursor-pointer hover:bg-white/5
                              transition-colors group"
                   draggable
                   onDragStart={(e) => {
                     e.dataTransfer.setData('media-id', m.id)
                     e.dataTransfer.setData('mime-type', m.mime_type)
                   }}
              >
                <div className="w-8 h-6 rounded bg-white/10 flex items-center justify-center flex-shrink-0">
                  {m.mime_type.startsWith('video/') ? (
                    <Film size={12} className="text-blue-400" />
                  ) : (
                    <Volume2 size={12} className="text-green-400" />
                  )}
                </div>
                <div className="min-w-0">
                  <p className="text-[10px] text-gray-300 truncate">{m.original_name}</p>
                  <p className="text-[10px] text-gray-600">{(m.size_bytes / 1024 / 1024).toFixed(1)} MB</p>
                </div>
              </div>
            ))}
            {(media ?? []).length === 0 && (
              <div className="flex flex-col items-center justify-center py-8 text-center">
                <Upload size={20} className="text-gray-600 mb-2" />
                <p className="text-[10px] text-gray-600">{t('motion_import_media_hint')}</p>
              </div>
            )}
          </div>
      </div>
    ) },
    inspector: { label: t('motion_inspector'), render: () => (
      <div className="flex flex-col h-full" style={{ background: '#0d0d0d' }}>
          <div className="px-3 py-2 border-b text-xs font-medium text-gray-400"
               style={{ borderColor: '#1f2937' }}>
            {t('motion_inspector')}
          </div>
          {(() => {
            const clip = selectedClip ? timeline?.tracks.flatMap(tr => tr.clips).find(c => c.id === selectedClip) : null
            if (!clip) return (
              <div className="flex items-center justify-center h-24">
                <p className="text-[10px] text-gray-600">{t('motion_select_clip')}</p>
              </div>
            )
            const Field = ({ label, value, min, max, step, onChange }: { label: string; value: number; min?: number; max?: number; step?: number; onChange: (v: number) => void }) => (
              <label className="flex items-center justify-between gap-2 mb-2">
                <span className="text-[10px] text-gray-500">{label}</span>
                <input type="number" value={value} min={min} max={max} step={step ?? 1}
                       onChange={e => onChange(Number(e.target.value))}
                       className="w-20 h-6 text-right text-[11px] rounded px-1.5 outline-none"
                       style={{ background: '#1a1a1a', border: '1px solid #333', color: '#e0e0e0' }} />
              </label>
            )
            const tf = clip.transform ?? { x: 0, y: 0, scale: 1, rotation: 0, opacity: 100, blend: 'source-over' }
            const patchTf = (p: Partial<typeof tf>) => updateClip(clip.id, { transform: { ...tf, ...p } })
            const Section = ({ title }: { title: string }) => (
              <p className="text-[10px] font-semibold uppercase tracking-wider text-gray-500 mt-3 mb-2 pb-1 border-b" style={{ borderColor: '#1f2937' }}>{title}</p>
            )
            return (
              <div className="p-3 overflow-y-auto">
                <p className="text-gray-400 font-medium text-xs">{t('motion_clip_selected')}</p>

                <Section title={t('motion_transform')} />
                <Field label={t('motion_tf_pos_x')}   value={Math.round(tf.x)} step={1}   onChange={v => patchTf({ x: v })} />
                <Field label={t('motion_tf_pos_y')}   value={Math.round(tf.y)} step={1}   onChange={v => patchTf({ y: v })} />
                <Field label={t('motion_tf_zoom')}    value={+(tf.scale).toFixed(3)} min={0.05} step={0.05} onChange={v => patchTf({ scale: Math.max(0.05, v) })} />
                <Field label={t('motion_tf_rotation')}value={Math.round(tf.rotation)} step={1} onChange={v => patchTf({ rotation: v })} />
                <Field label={t('motion_tf_opacity')} value={Math.round(tf.opacity)} min={0} max={100} step={1} onChange={v => patchTf({ opacity: Math.max(0, Math.min(100, v)) })} />
                <label className="flex items-center justify-between gap-2 mb-2">
                  <span className="text-[10px] text-gray-500">{t('motion_tf_blend')}</span>
                  <select value={tf.blend} onChange={e => patchTf({ blend: e.target.value })}
                          className="w-28 h-6 text-[11px] rounded px-1 outline-none"
                          style={{ background: '#1a1a1a', border: '1px solid #333', color: '#e0e0e0' }}>
                    {['source-over','screen','multiply','overlay','lighten','darken','color-dodge','difference'].map(b => (
                      <option key={b} value={b}>{b === 'source-over' ? t('motion_blend_normal') : b}</option>
                    ))}
                  </select>
                </label>
                {(tf.x !== 0 || tf.y !== 0 || tf.scale !== 1 || tf.rotation !== 0 || tf.opacity !== 100 || tf.blend !== 'source-over') && (
                  <button onClick={() => updateClip(clip.id, { transform: { x: 0, y: 0, scale: 1, rotation: 0, opacity: 100, blend: 'source-over' } })}
                          className="text-[10px] text-gray-500 hover:text-white mt-1">{t('motion_tf_reset')}</button>
                )}

                <Section title={t('motion_clip')} />
                <Field label={t('motion_clip_start')}    value={clip.startFrame} min={0} onChange={v => { const dur = clip.endFrame - clip.startFrame; updateClip(clip.id, { startFrame: Math.max(0, v), endFrame: Math.max(0, v) + dur }) }} />
                <Field label={t('motion_clip_duration')} value={clip.endFrame - clip.startFrame} min={1} onChange={v => updateClip(clip.id, { endFrame: clip.startFrame + Math.max(1, v) })} />
                {!clip.text && <Field label={t('motion_clip_speed')}    value={clip.speed} min={0.1} max={8} step={0.1} onChange={v => updateClip(clip.id, { speed: Math.max(0.1, v) })} />}
                {!clip.text && <Field label={t('motion_clip_volume')}   value={clip.volume} min={0} max={1} step={0.05} onChange={v => updateClip(clip.id, { volume: Math.max(0, Math.min(1, v)) })} />}
                <Field label={t('motion_clip_fade_in')}  value={clip.fadeIn ?? 0}  min={0} onChange={v => updateClip(clip.id, { fadeIn: Math.max(0, Math.round(v)) })} />
                <Field label={t('motion_clip_fade_out')} value={clip.fadeOut ?? 0} min={0} onChange={v => updateClip(clip.id, { fadeOut: Math.max(0, Math.round(v)) })} />

                {clip.text && (() => {
                  const tx = clip.text
                  const patchText = (p: Partial<typeof tx>) => updateClip(clip.id, { text: { ...tx, ...p } })
                  return (
                    <>
                      <Section title={t('motion_text')} />
                      <textarea value={tx.content} onChange={e => patchText({ content: e.target.value })} rows={2}
                                className="w-full text-[11px] rounded px-1.5 py-1 outline-none mb-2 resize-none"
                                style={{ background: '#1a1a1a', border: '1px solid #333', color: '#e0e0e0' }} />
                      <Field label={t('motion_text_size')} value={tx.fontSize} min={4} max={400} onChange={v => patchText({ fontSize: Math.max(4, v) })} />
                      <label className="flex items-center justify-between gap-2 mb-2">
                        <span className="text-[10px] text-gray-500">{t('motion_text_color')}</span>
                        <input type="color" value={tx.color} onChange={e => patchText({ color: e.target.value })} className="w-20 h-6 rounded bg-transparent" />
                      </label>
                      <label className="flex items-center justify-between gap-2 mb-2">
                        <span className="text-[10px] text-gray-500">{t('motion_text_align')}</span>
                        <select value={tx.align} onChange={e => patchText({ align: e.target.value as 'left'|'center'|'right' })}
                                className="w-28 h-6 text-[11px] rounded px-1 outline-none" style={{ background: '#1a1a1a', border: '1px solid #333', color: '#e0e0e0' }}>
                          <option value="left">{t('motion_text_left')}</option>
                          <option value="center">{t('motion_text_center')}</option>
                          <option value="right">{t('motion_text_right')}</option>
                        </select>
                      </label>
                      <div className="flex gap-3 mb-2">
                        <label className="flex items-center gap-1 text-[10px] text-gray-500"><input type="checkbox" checked={tx.bold} onChange={e => patchText({ bold: e.target.checked })} />{t('motion_text_bold')}</label>
                        <label className="flex items-center gap-1 text-[10px] text-gray-500"><input type="checkbox" checked={tx.italic} onChange={e => patchText({ italic: e.target.checked })} />{t('motion_text_italic')}</label>
                      </div>
                      <Field label={t('motion_text_outline')} value={tx.strokeWidth ?? 0} min={0} max={40} onChange={v => patchText({ strokeWidth: Math.max(0, v) })} />
                      <Field label={t('motion_tf_pos_x')} value={Math.round(tx.x)} step={1} onChange={v => patchText({ x: v })} />
                      <Field label={t('motion_tf_pos_y')} value={Math.round(tx.y)} step={1} onChange={v => patchText({ y: v })} />
                    </>
                  )
                })()}

                {!clip.text && <Section title={t('motion_effects')} />}
                {!clip.text && (clip.effects ?? []).length === 0 && (
                  <p className="text-[10px] text-gray-600 mb-2">{t('motion_no_effects')}</p>
                )}
                {!clip.text && (clip.effects ?? []).map((e, i) => {
                  const d = EFFECT_DEFS[e.type]; if (!d) return null
                  const val = Number((e.params as { value?: number })?.value ?? d.def)
                  return (
                    <div key={i} className="mb-2">
                      <div className="flex items-center justify-between mb-0.5">
                        <span className="text-[10px] text-gray-400">{t(d.labelKey)}</span>
                        <button onClick={() => removeEffect(clip.id, i)} className="text-gray-600 hover:text-[#e84a4a]"><Trash2 size={10} /></button>
                      </div>
                      <RangeSlider min={d.min} max={d.max} step={d.step} value={val}
                             onChange={v => { updateEffect(clip.id, i, v); commitEffects() }}
                             className="w-full" accent="#a855f7" trackColor="rgba(255,255,255,0.15)" aria-label={t(d.labelKey)} />
                    </div>
                  )
                })}
              </div>
            )
          })()}
      </div>
    ) },
    effects: { label: t('motion_effects'), render: () => (
      <div className="flex flex-col h-full" style={{ background: '#0d0d0d' }}>
        <div className="px-3 py-2 border-b text-xs font-medium text-gray-400" style={{ borderColor: '#1f2937' }}>
          {t('motion_effects')}
        </div>
        {!selectedClip ? (
          <div className="flex items-center justify-center h-24"><p className="text-[10px] text-gray-600">{t('motion_select_clip')}</p></div>
        ) : (
          <div className="p-2 grid grid-cols-2 gap-1.5">
            {Object.entries(EFFECT_DEFS).map(([type, d]) => (
              <button key={type} onClick={() => addEffect(selectedClip, type)}
                      className="flex items-center gap-1.5 px-2 py-2 rounded text-[10px] text-gray-300 hover:bg-white/5 border transition-colors"
                      style={{ borderColor: '#1f2937' }}>
                <Wand2 size={12} className="text-[#a855f7] flex-shrink-0" />
                <span className="truncate">{t(d.labelKey)}</span>
              </button>
            ))}
          </div>
        )}
      </div>
    ) },
  }

  return (
    <>
      {showExport && (
        <ExportModal project={project} timeline={timeline} media={media} onClose={() => setShowExport(false)} />
      )}
      <EditorShell theme={C}
        chromeless
        topbarHeight={64}
        onBack={() => navigate('/paintsharp/motion')}
        title={titleDraft}
        onTitleChange={setTitleDraft}
        onTitleCommit={commitTitle}
        titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
        subtitle="Motion"
        docInfo={`${project.composition.width}×${project.composition.height} · ${fps}fps`}
        onDelete={() => trashMut.mutate()}
        deleteTitle={t('motion_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
        deleteConfirm={{
          title: t('motion_delete_confirm_title', { defaultValue: 'Supprimer ce projet ?' }),
          message: t('motion_delete_confirm_msg', { defaultValue: 'Le projet sera déplacé dans la corbeille.' }),
          confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
          variant: 'danger',
        }}
        menus={paintsharpMenus(t, {
          onSave:   handleSave,
          onExport: () => setShowExport(true), exportLabel: t('common_export'),
          onClose:  () => navigate('/paintsharp/motion'),
        })}
        topbarActions={<>
          <button onClick={undo} disabled={!histRef.current.past.length} title={`${t('motion_undo', { defaultValue: 'Annuler' })} (Ctrl+Z)`}
                  className="p-1.5 rounded hover:bg-white/10 disabled:opacity-30 text-gray-300"><Undo2 size={15} /></button>
          <button onClick={redo} disabled={!histRef.current.future.length} title={`${t('motion_redo', { defaultValue: 'Rétablir' })} (Ctrl+Y)`}
                  className="p-1.5 rounded hover:bg-white/10 disabled:opacity-30 text-gray-300"><Redo2 size={15} /></button>
          <Button variant="secondary" size="sm" onClick={handleSave} disabled={isSaving || saveTimelineMut.isPending} className="text-xs">{isSaving ? t('motion_saving') : t('common_save')}</Button>
          <Button size="sm" icon={<Download size={12} />} onClick={() => setShowExport(true)} className="text-xs">{t('common_export')}</Button>
        </>}
        optionsBar={<>
            <button onClick={() => setCurrentFrame(0)} className="text-gray-400 hover:text-white transition-colors">
              <SkipBack size={16} />
            </button>
            <button
              onClick={() => { setIsPlaying(v => !v); lastTimeRef.current = 0 }}
              className="w-8 h-8 rounded-full flex items-center justify-center
                         bg-white hover:bg-gray-200 transition-colors text-black"
            >
              {isPlaying ? <Pause size={14} /> : <Play size={14} />}
            </button>
            <button onClick={() => setCurrentFrame(maxFrame)} className="text-gray-400 hover:text-white transition-colors">
              <SkipForward size={16} />
            </button>
            <button onClick={splitAtPlayhead} disabled={!selectedClip}
                    title={t('motion_split')}
                    className="text-gray-400 hover:text-white transition-colors disabled:opacity-30 ml-1">
              <Scissors size={15} />
            </button>

            <span className="text-xs font-mono text-gray-400 ml-2">
              {currentMs} / {totalMs}
            </span>

            <div className="flex-1" />

            {/* Zoom */}
            <button onClick={() => setPxPerFrame(v => Math.max(0.5, v / 1.5))}
                    className="text-gray-500 hover:text-white transition-colors">
              <ZoomOut size={14} />
            </button>
            <span className="text-[10px] text-gray-600 w-10 text-center">
              {pxPerFrame.toFixed(1)}px
            </span>
            <button onClick={() => setPxPerFrame(v => Math.min(20, v * 1.5))}
                    className="text-gray-500 hover:text-white transition-colors">
              <ZoomIn size={14} />
            </button>
        </>}
        bottomBar={
      <div className="flex-shrink-0" style={{ height: 260, background: '#0d0d0d', borderTop: '1px solid #1f2937' }}>
        {/* Timeline toolbar */}
        <div className="flex items-center gap-2 px-3 h-8 border-b" style={{ borderColor: '#1f2937' }}>
          <span className="text-[10px] text-gray-500">{t('motion_tracks')}</span>
          <button
            onClick={() => addTrack('video')}
            className="flex items-center gap-1 px-2 py-0.5 text-[10px] rounded border
                       hover:bg-white/5 transition-colors text-gray-400 hover:text-white"
            style={{ borderColor: '#374151' }}
          >
            <Plus size={10} />
            {t('motion_track_video')}
          </button>
          <button
            onClick={() => addTrack('audio')}
            className="flex items-center gap-1 px-2 py-0.5 text-[10px] rounded border
                       hover:bg-white/5 transition-colors text-gray-400 hover:text-white"
            style={{ borderColor: '#374151' }}
          >
            <Plus size={10} />
            {t('motion_track_audio')}
          </button>
          <button
            onClick={addText}
            className="flex items-center gap-1 px-2 py-0.5 text-[10px] rounded border
                       hover:bg-white/5 transition-colors text-gray-400 hover:text-white"
            style={{ borderColor: '#374151' }}
          >
            <Type size={10} />
            {t('motion_add_text', { defaultValue: 'Texte' })}
          </button>
          <div className="flex-1" />
          <button onClick={() => setScrollLeft(s => Math.max(0, s - 100))} className="text-gray-600 hover:text-gray-400">
            <ChevronLeft size={12} />
          </button>
          <button onClick={() => setScrollLeft(s => s + 100)} className="text-gray-600 hover:text-gray-400">
            <ChevronRight size={12} />
          </button>
        </div>

        {/* Ruler */}
        <div className="flex border-b" style={{ borderColor: '#1f2937', height: 24 }}>
          <div className="w-48 flex-shrink-0 border-r" style={{ borderColor: '#1f2937', background: '#0a0a0a' }} />
          <div className="flex-1 overflow-hidden">
            <TimelineRuler
              fps={fps}
              totalFrames={maxFrame}
              pxPerFrame={pxPerFrame}
              scrollLeft={scrollLeft}
            />
          </div>
        </div>

        {/* Tracks */}
        <div
          ref={timelineRef}
          className="overflow-y-auto"
          style={{ height: 260 - 8 - 24 }}
          onDrop={(e) => {
            e.preventDefault()
            const mediaId  = e.dataTransfer.getData('media-id')
            const mimeType = e.dataTransfer.getData('mime-type')
            if (!mediaId || !timeline) return

            const trackType: VideoTrack['type'] = mimeType.startsWith('audio/') ? 'audio' : 'video'
            const existingTrack = timeline.tracks.find(t => t.type === trackType)

            const mediaItem = media?.find(m => m.id === mediaId)
            const dur = Math.floor((Number((mediaItem?.probe_data as Record<string, unknown>)?.duration ?? 5)) * fps)

            const newClip: VideoClip = {
              id:         uid(),
              mediaId,
              trackId:    existingTrack?.id ?? '',
              startFrame: 0,
              endFrame:   dur,
              inPoint:    0,
              outPoint:   dur,
              speed:      1,
              volume:     1,
              effects:    [],
            }

            if (existingTrack) {
              setTimeline(t => t ? {
                ...t,
                tracks: t.tracks.map(tr =>
                  tr.id === existingTrack.id
                    ? { ...tr, clips: [...tr.clips, { ...newClip, trackId: tr.id }] }
                    : tr
                ),
              } : t)
            } else {
              const newTrack: VideoTrack = {
                id:     uid(),
                type:   trackType,
                name:   trackType === 'video' ? t('motion_track_video') : t('motion_track_audio'),
                muted:  false,
                locked: false,
                height: 48,
                clips:  [{ ...newClip, trackId: '' }],
              }
              setTimeline(t => t ? { ...t, tracks: [...t.tracks, newTrack] } : t)
            }
          }}
          onDragOver={(e) => e.preventDefault()}
        >
          {timeline.tracks.length === 0 ? (
            <div className="flex flex-col items-center justify-center h-full gap-2">
              <Film size={20} className="text-gray-700" />
              <p className="text-[10px] text-gray-600">
                {t('motion_empty_timeline')}
              </p>
            </div>
          ) : (
            timeline.tracks.map(track => (
              <TrackRow
                key={track.id}
                track={track}
                media={media ?? []}
                pxPerFrame={pxPerFrame}
                currentFrame={currentFrame}
                scrollLeft={scrollLeft}

                onDeleteClip={deleteClip}
                selectedClipId={selectedClip}
                onSelectClip={setSelectedClip}
                onClipMouseDown={onClipMouseDown}
                onClipContextMenu={onClipContextMenu}
              />
            ))
          )}
        </div>
      </div>
        }>
        <DockArea theme={C} storageKey="kubuno:paintsharp:motionDockLayout" viewportBg="#050505"
          defaultArrangement={{ left: [['media', 'effects']], right: [['inspector']] }} panels={motionPanels}>
        <div ref={previewWrapRef}
             className="relative w-full h-full flex flex-col items-center justify-center p-2 overflow-hidden" style={{ background: '#050505' }}
             onMouseDown={(e) => { if (e.button === 1) { e.preventDefault(); panDragRef.current = { x: e.clientX, y: e.clientY, px: viewPan.x, py: viewPan.y } } }}
             onMouseMove={(e) => { const pd = panDragRef.current; if (pd) setViewPan({ x: pd.px + (e.clientX - pd.x), y: pd.py + (e.clientY - pd.y) }) }}
             onMouseUp={() => { panDragRef.current = null }}
             onMouseLeave={() => { panDragRef.current = null }}>
          <div className="text-[10px] text-gray-600 mb-1">{t('motion_program')}</div>
          <div className="relative w-full" style={{ aspectRatio: `${project.composition.width}/${project.composition.height}`, maxHeight: '100%', transform: `translate(${viewPan.x}px, ${viewPan.y}px) scale(${viewZoom})` }}>
            <canvas ref={previewCanvasRef} className="w-full h-full rounded" style={{ background: '#000' }} />
          </div>
          <div className="text-[10px] text-gray-500 mt-1 font-mono">{currentMs}</div>
          {/* Zoom controls (Layer-style) */}
          <div className="absolute bottom-3 right-3 flex items-center gap-1 px-1.5 py-1 rounded-lg" style={{ background: 'rgba(0,0,0,0.6)', border: '1px solid #1f2937' }}>
            <button onClick={() => zoomAt(1 / 1.2)} className="w-6 h-6 flex items-center justify-center rounded text-gray-400 hover:bg-white/10"><ZoomOut size={13} /></button>
            <button onClick={resetView} className="px-1.5 text-[10px] font-mono text-gray-400 hover:text-white" title={t('motion_zoom_reset')}>{Math.round(viewZoom * 100)}%</button>
            <button onClick={() => zoomAt(1.2)} className="w-6 h-6 flex items-center justify-center rounded text-gray-400 hover:bg-white/10"><ZoomIn size={13} /></button>
          </div>
        </div>
        </DockArea>
      </EditorShell>
      {ctx.menu}
    </>
  )
}