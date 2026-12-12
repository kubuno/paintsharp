import { useRef, useState, useEffect, useCallback, useLayoutEffect, lazy, Suspense } from 'react'
import { useTranslation } from 'react-i18next'
import { useParams, useNavigate } from 'react-router-dom'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Download, ZoomIn, ZoomOut, Plus, Eye, EyeOff, Trash2, ChevronDown, ChevronRight as ChevronRightIcon, MousePointer, Square, Type, Image as ImageIcon, Layers, GripVertical, PenTool, Brush, Undo2, Redo2 } from 'lucide-react'
import { uid } from '../shared/uid'
import { keyframeApi, type AnimData, type AnimLayer, type AnimProperty, type AnimKeyframe, type EasingDef, type VectorPageData } from '../api'
import { pageDataToSvg } from '../apex/apexSvg'
import { exportFramesToMp4, webCodecsAvailable } from '../motion/frameExport'
import { signedUrl, downloadSignedUrl } from '@kubuno/sdk'
import { useFilesDialogStore } from '@kubuno/drive'
import { EditorShell, DockArea, paintsharpMenus, useContextMenu, type CtxItem } from '../ui'
import { useDebouncedAutosave } from '../shared/useAutosave'
import { C, SceneRenderer, kfNum, kfLayerSize, kfLocalToWorld, kfHitLayer, KF_OPPOSITE, kfHandleLocals, kfHandleWorld } from './editor/engine'
import { PROP_KEYS, TransportBar, GraphEditor, LayerTrackRow, TimelineRuler, Playhead, PropertiesPanel } from './editor/Panels'


// The frame-by-frame editors are the REAL Apex / Layer editors mounted in embedded
// mode (full-screen) - so every feature they gain is instantly available here.
const ApexEditor  = lazy(() => import('../apex/ApexEditorPage'))
const LayerEditor = lazy(() => import('../layer/LayerEditorPage'))

// Rasterise an SVG string to a PNG data URL at the given size (for cel display).
function rasterizeSvg(svg: string, w: number, h: number): Promise<string> {
  return new Promise(res => {
    const img = new Image()
    img.onload = () => { const c = document.createElement('canvas'); c.width = w; c.height = h; const ctx = c.getContext('2d'); if (!ctx) return res(''); ctx.drawImage(img, 0, 0, w, h); res(c.toDataURL('image/png')) }
    img.onerror = () => res('')
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg)
  })
}

// ─────────────────────────────────────────────────────────────────────────────
// Main editor
// ─────────────────────────────────────────────────────────────────────────────

export default function KeyframeEditorPage() {
  const { t } = useTranslation('paintsharp')
  const { id }  = useParams<{ id: string }>()
  const navigate = useNavigate()

  // ── Server state ──────────────────────────────────────────────────────────
  const { data: anim, isLoading } = useQuery({
    queryKey: ['paintsharp-animation', id],
    queryFn:  () => keyframeApi.getAnimation(id!).then(r => r.data),
    enabled:  !!id,
  })

  const saveMut = useMutation({
    mutationFn: (d: AnimData) => keyframeApi.saveData(id!, d),
  })

  const qc = useQueryClient()

  // ── Editable title (standard WorkspaceShell) - synced from the animation ─
  // NB: animations have no `is_starred` field (model/API without favourites)
  // -> no star for Keyframe (like Motion).
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (anim?.title != null) setTitleDraft(anim.title) }, [anim?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => keyframeApi.updateAnimation(id!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['paintsharp-animation', id] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => keyframeApi.trashAnimation(id!),
    onSuccess: () => { navigate('/paintsharp/keyframe') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== anim?.title) renameMut.mutate(v)
    else if (!v && anim?.title) setTitleDraft(anim.title)
  }

  // ── Local animation state ─────────────────────────────────────────────────
  const [animData, setAnimData] = useState<AnimData | null>(null)
  const [comp, setComp]         = useState({ width: 720, height: 480, fps: 24, duration_frames: 120, background: '#1a1a2e', pixelRatio: 1 })

  // Reliable autosave (debounce + flush on unmount/close) - complements the
  // existing event-driven saves so nothing is lost.
  useDebouncedAutosave(animData, !!id && !!animData, (d) => { if (d) saveMut.mutate(d) })

  useEffect(() => {
    if (!anim) return
    setAnimData(anim.anim_data)
    setComp(c => ({ ...c, ...anim.composition }))
  }, [anim])

  // ── Playback ──────────────────────────────────────────────────────────────
  const [frame,     setFrame]     = useState(0)
  const [isPlaying, setIsPlaying] = useState(false)
  const [looping,   setLooping]   = useState(true)
  const rafRef  = useRef<number>(0)
  const lastRef = useRef<number>(0)
  const accRef  = useRef<number>(0)

  useEffect(() => {
    if (!isPlaying) { cancelAnimationFrame(rafRef.current); return }
    const tick = (now: number) => {
      if (lastRef.current) {
        accRef.current += (now - lastRef.current) / 1000
        const fpp = 1 / comp.fps
        while (accRef.current >= fpp) {
          accRef.current -= fpp
          setFrame(f => {
            const next = f + 1
            if (next >= comp.duration_frames) return looping ? 0 : comp.duration_frames - 1
            return next
          })
        }
      }
      lastRef.current = now
      rafRef.current  = requestAnimationFrame(tick)
    }
    lastRef.current = 0
    accRef.current  = 0
    rafRef.current  = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(rafRef.current)
  }, [isPlaying, looping, comp.fps, comp.duration_frames])

  const handlePlayPause = () => setIsPlaying(p => !p)

  // ── Canvas rendering ──────────────────────────────────────────────────────
  const canvasRef    = useRef<HTMLCanvasElement>(null)
  const rendererRef  = useRef<SceneRenderer | null>(null)
  const renderSizeRef = useRef<string>('')
  const containerRef = useRef<HTMLDivElement>(null)
  const [sceneScale, setSceneScale] = useState(1)
  // Zoom / pan of the work area (Layer-style).
  const [viewZoom, setViewZoom] = useState(1)
  const [viewPan,  setViewPan]  = useState({ x: 0, y: 0 })
  const zoomRef = useRef(1); useEffect(() => { zoomRef.current = viewZoom }, [viewZoom])
  const panDragRef = useRef<{ x: number; y: number; px: number; py: number } | null>(null)
  const resetView = useCallback(() => { setViewZoom(1); setViewPan({ x: 0, y: 0 }) }, [])
  const zoomAt = useCallback((factor: number, clientX?: number, clientY?: number) => {
    const cont = containerRef.current; if (!cont) return
    const r = cont.getBoundingClientRect()
    const cx = clientX ?? r.left + r.width / 2, cy = clientY ?? r.top + r.height / 2
    const nz = Math.max(0.1, Math.min(8, zoomRef.current * factor))
    const k = nz / zoomRef.current
    setViewZoom(nz)
    setViewPan(p => ({ x: k * p.x + (1 - k) * (cx - (r.left + r.width / 2)), y: k * p.y + (1 - k) * (cy - (r.top + r.height / 2)) }))
  }, [])

  // Wheel: Ctrl/Cmd = zoom (centred on cursor), otherwise pan.
  useEffect(() => {
    const cont = containerRef.current; if (!cont) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      if (e.ctrlKey || e.metaKey) zoomAt(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX, e.clientY)
      else setViewPan(p => ({ x: p.x - e.deltaX, y: p.y - e.deltaY }))
    }
    cont.addEventListener('wheel', onWheel, { passive: false })
    return () => cont.removeEventListener('wheel', onWheel)
  }, [zoomAt])


  useEffect(() => {
    if (!canvasRef.current || !containerRef.current) return
    const ro = new ResizeObserver(entries => {
      const { width, height } = entries[0].contentRect
      const sx = (width  - 40) / comp.width
      const sy = (height - 40) / comp.height
      setSceneScale(Math.min(sx, sy, 1))
    })
    ro.observe(containerRef.current)
    return () => ro.disconnect()
  }, [comp.width, comp.height])

  // ── Selection ─────────────────────────────────────────────────────────────
  const [selectedLayerId, setSelectedLayerId] = useState<string | null>(null)
  const [selectedKfIds,   setSelectedKfIds]   = useState<Set<string>>(new Set())
  const [expandedLayers,  setExpandedLayers]  = useState<Set<string>>(new Set())
  // Direct editing on the scene.
  const [tool,    setTool]    = useState<'select' | 'rectangle' | 'text'>('select')
  const [autoKey, setAutoKey] = useState(false)   // records a keyframe on every change
  const [onion,   setOnion]   = useState(false)   // pelure d'oignon
  // Frame-by-frame drawing: when set, the real Apex/Layer editor is mounted full-screen
  // to paint the cel layer `layerId` at the current frame.
  const [drawState, setDrawState] = useState<{ layerId: string; kind: 'vector' | 'raster' } | null>(null)

  // Creates the renderer lazily (the canvas is guaranteed to be mounted once
  // animData is loaded) and recreates it when the composition size changes; otherwise
  // the canvas stayed at 300x150 when canvasRef was not ready at mount.
  useLayoutEffect(() => {
    if (!canvasRef.current || !animData) return
    const key = `${comp.width}x${comp.height}`
    if (!rendererRef.current || renderSizeRef.current !== key) {
      rendererRef.current = new SceneRenderer(canvasRef.current, comp.width, comp.height)
      renderSizeRef.current = key
    }
    rendererRef.current.render(animData, frame, comp.background, selectedLayerId, onion ? [frame - 2, frame - 1, frame + 1, frame + 2] : undefined)
  }, [animData, frame, comp.background, comp.width, comp.height, selectedLayerId, onion])

  const selectedLayer = animData?.layers.find(l => l.id === selectedLayerId) ?? null
  const firstSelectedKf = selectedLayer
    ? PROP_KEYS.flatMap(({ key }) => {
        const prop = selectedLayer.properties[key] as AnimProperty<number> | undefined
        return prop?.keyframes.filter(k => selectedKfIds.has(k.id)) ?? []
      })[0] ?? null
    : null

  const selectKf = (id: string, multi: boolean) => {
    setSelectedKfIds(prev => {
      if (multi) {
        const next = new Set(prev)
        next.has(id) ? next.delete(id) : next.add(id)
        return next
      }
      return new Set([id])
    })
  }

  // ── Timeline scroll ───────────────────────────────────────────────────────
  const [tlZoom,    setTlZoom]   = useState(1)
  const [tlScrollX, setTlScrollX] = useState(0)
  const PX_PER_FRAME = 4 * tlZoom
  const tlBodyRef    = useRef<HTMLDivElement>(null)
  const layerListRef = useRef<HTMLDivElement>(null)

  const syncScroll = (e: React.UIEvent<HTMLDivElement>) => {
    setTlScrollX(e.currentTarget.scrollLeft)
    if (layerListRef.current) {
      layerListRef.current.scrollTop = e.currentTarget.scrollTop
    }
  }
  const syncScrollLeft = (e: React.UIEvent<HTMLDivElement>) => {
    if (tlBodyRef.current) {
      tlBodyRef.current.scrollTop = e.currentTarget.scrollTop
    }
  }

  // ── Keyframe editing ──────────────────────────────────────────────────────
  // ── Undo / Redo (debounced AnimData snapshots) ──────────────────────────────
  const histRef = useRef<{ past: string[]; future: string[]; last: string; suppress: boolean }>({ past: [], future: [], last: '', suppress: false })
  const [, setHistTick] = useState(0)
  useEffect(() => {
    if (!animData) return
    const json = JSON.stringify(animData)
    const h = histRef.current
    if (json === h.last) return
    if (h.suppress) { h.last = json; h.suppress = false; return }
    const handle = setTimeout(() => {
      if (h.last) { h.past.push(h.last); if (h.past.length > 60) h.past.shift() }
      h.future = []; h.last = json; setHistTick(v => v + 1)
    }, 420)
    return () => clearTimeout(handle)
  }, [animData])
  const undoAnim = useCallback(() => {
    const h = histRef.current; if (!h.past.length) return
    h.future.push(h.last); const prev = h.past.pop()!; h.last = prev; h.suppress = true
    const d = JSON.parse(prev) as AnimData; setAnimData(d); saveMut.mutate(d); setHistTick(v => v + 1)
  }, [saveMut])
  const redoAnim = useCallback(() => {
    const h = histRef.current; if (!h.future.length) return
    h.past.push(h.last); const next = h.future.pop()!; h.last = next; h.suppress = true
    const d = JSON.parse(next) as AnimData; setAnimData(d); saveMut.mutate(d); setHistTick(v => v + 1)
  }, [saveMut])

  const updateAnimData = useCallback((updater: (d: AnimData) => AnimData) => {
    setAnimData(prev => {
      if (!prev) return prev
      const next = updater(prev)
      saveMut.mutate(next)
      return next
    })
  }, [saveMut])

  const handleKfMove = useCallback((kfId: string, newFrame: number) => {
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => ({
        ...l,
        properties: Object.fromEntries(
          Object.entries(l.properties).map(([k, p]) => {
            const prop = p as AnimProperty<number>
            return [k, {
              ...prop,
              keyframes: prop.keyframes.map((kf: AnimKeyframe<number>) =>
                kf.id === kfId ? { ...kf, frame: newFrame } : kf
              ).sort((a: AnimKeyframe<number>, b: AnimKeyframe<number>) => a.frame - b.frame),
            }]
          })
        ) as unknown as AnimLayer['properties'],
      })),
    }))
  }, [updateAnimData])

  const handleToggleKeyframe = useCallback((
    layerId: string, propKey: string, atFrame: number, currentVal: number
  ) => {
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => {
        if (l.id !== layerId) return l
        const prop = l.properties[propKey as keyof typeof l.properties] as AnimProperty<number>
        if (!prop) return l
        const existing = prop.keyframes.findIndex(k => k.frame === atFrame)
        const newKfs = existing >= 0
          ? prop.keyframes.filter((_, i) => i !== existing)
          : [...prop.keyframes, {
              id:            uid(),
              frame:         atFrame,
              value:         currentVal,
              interpolation: 'bezier' as const,
              easing:        { type: 'cubic-bezier' as const, cx1: 0.42, cy1: 0, cx2: 0.58, cy2: 1 },
              handleIn:      { x: 0, y: 0 },
              handleOut:     { x: 0, y: 0 },
            }].sort((a, b) => a.frame - b.frame)

        return {
          ...l,
          properties: {
            ...l.properties,
            [propKey]: { ...prop, keyframes: newKfs },
          },
        }
      }),
    }))
  }, [updateAnimData])

  const handleApplyEasingPreset = useCallback((preset: EasingDef) => {
    if (selectedKfIds.size === 0) return
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => ({
        ...l,
        properties: Object.fromEntries(
          Object.entries(l.properties).map(([k, p]) => {
            const prop = p as AnimProperty<number>
            return [k, {
              ...prop,
              keyframes: prop.keyframes.map((kf: AnimKeyframe<number>) =>
                selectedKfIds.has(kf.id) ? { ...kf, easing: preset } : kf
              ),
            }]
          })
        ) as unknown as AnimLayer['properties'],
      })),
    }))
  }, [selectedKfIds, updateAnimData])

  const handleUpdateProp = useCallback((layerId: string, propKey: string, value: number) => {
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => {
        if (l.id !== layerId) return l
        const prop = l.properties[propKey as keyof typeof l.properties] as AnimProperty<number>
        if (!prop) return l
        const hasKf = prop.keyframes.some(k => k.frame === frame)
        return {
          ...l,
          properties: {
            ...l.properties,
            [propKey]: hasKf
              ? {
                  ...prop,
                  keyframes: prop.keyframes.map(k =>
                    k.frame === frame ? { ...k, value } : k
                  ),
                }
              : { ...prop, staticValue: value },
          },
        }
      }),
    }))
  }, [updateAnimData, frame])

  const handleAddLayer = useCallback(() => {
    const id = uid()
    const make = (v: number): AnimProperty<number> => ({ staticValue: v, keyframes: [] })
    const newLayer: AnimLayer = {
      id, type: 'shape', name: t('keyframe_new_layer'),
      parentId: null, inPoint: 0, outPoint: comp.duration_frames,
      solo: false, locked: false, visible: true, blendMode: 'normal',
      data: { type: 'shape', shape: 'rect', width: 100, height: 100, cornerRadius: 0 },
      effects: [],
      properties: {
        positionX:   make(comp.width / 2 - 50),
        positionY:   make(comp.height / 2 - 50),
        rotation:    make(0),
        scaleX:      make(1),
        scaleY:      make(1),
        opacity:     make(100),
        anchorX:     make(0),
        anchorY:     make(0),
        fillColor:   { staticValue: '#4a90e8', keyframes: [] } as AnimProperty<string>,
        strokeWidth: make(0),
        strokeColor: { staticValue: 'transparent', keyframes: [] } as AnimProperty<string>,
      },
    }
    updateAnimData(d => ({ ...d, layers: [newLayer, ...d.layers] }))
    setSelectedLayerId(id)
  }, [updateAnimData, comp, t])

  // ── Frame-by-frame (cel) drawing ────────────────────────────────────────────
  const make0 = (v: number): AnimProperty<number> => ({ staticValue: v, keyframes: [] })
  const newPaintLayer = useCallback((): string => {
    const id = uid()
    const layer: AnimLayer = {
      id, type: 'paint', name: t('keyframe_paint_layer', { defaultValue: 'Dessin' }),
      parentId: null, inPoint: 0, outPoint: comp.duration_frames,
      solo: false, locked: false, visible: true, blendMode: 'normal',
      data: { type: 'paint', width: comp.width, height: comp.height, frames: {}, vframes: {} },
      effects: [],
      properties: {
        positionX: make0(0), positionY: make0(0), rotation: make0(0),
        scaleX: make0(1), scaleY: make0(1), opacity: make0(100), anchorX: make0(0), anchorY: make0(0),
      },
    }
    updateAnimData(d => ({ ...d, layers: [layer, ...d.layers] }))
    setSelectedLayerId(id)
    return id
  }, [updateAnimData, comp, t]) // eslint-disable-line react-hooks/exhaustive-deps

  // Open the embedded editor (real Apex / Layer) to draw the current frame. Reuses
  // the selected paint layer or creates one.
  const openDraw = useCallback((kind: 'vector' | 'raster') => {
    setIsPlaying(false)
    // Prefer the selected paint layer, else the topmost existing one, else create.
    const sel = animData?.layers.find(l => l.id === selectedLayerId && l.data.type === 'paint')
    const any = animData?.layers.find(l => l.data.type === 'paint')
    const layerId = sel ? sel.id : (any ? any.id : newPaintLayer())
    if (any && !sel) setSelectedLayerId(any.id)
    setDrawState({ layerId, kind })
  }, [animData, selectedLayerId, newPaintLayer])

  // Store a drawn cel back into the layer at the current frame.
  const commitVector = useCallback(async (pageData: VectorPageData) => {
    if (!drawState) return
    const png = await rasterizeSvg(pageDataToSvg(pageData), comp.width, comp.height)
    const fk = String(frame)
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => l.id === drawState.layerId && l.data.type === 'paint'
        ? { ...l, data: { ...l.data, frames: { ...l.data.frames, [fk]: png }, vframes: { ...(l.data.vframes ?? {}), [fk]: pageData } } }
        : l),
    }))
  }, [drawState, comp.width, comp.height, frame, updateAnimData])

  // Store a raster cel (PNG) from the embedded Layer editor at the current frame.
  const commitRaster = useCallback((png: string) => {
    if (!drawState) return
    const fk = String(frame)
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l => l.id === drawState.layerId && l.data.type === 'paint'
        ? { ...l, data: { ...l.data, frames: { ...l.data.frames, [fk]: png } } }
        : l),
    }))
  }, [drawState, frame, updateAnimData])

  const handleImportImage = useCallback(async () => {
    const file = await useFilesDialogStore.getState().openFile({
      title: t('keyframe_import_image'),
      acceptMimes: ['image/*'],
    })
    if (!file) return
    const layerId = uid()
    const make    = (v: number): AnimProperty<number> => ({ staticValue: v, keyframes: [] })
    const imgUrl  = `/api/v1/drive/${file.id}/download`
    const newLayer: AnimLayer = {
      id: layerId, type: 'image', name: file.name,
      parentId: null, inPoint: 0, outPoint: comp.duration_frames,
      solo: false, locked: false, visible: true, blendMode: 'normal',
      data: { type: 'image', assetId: file.id, width: 400, height: 300, storagePath: imgUrl } as unknown as AnimLayer['data'],
      effects: [],
      properties: {
        positionX:   make(comp.width  / 2 - 200),
        positionY:   make(comp.height / 2 - 150),
        rotation:    make(0),
        scaleX:      make(1),
        scaleY:      make(1),
        opacity:     make(100),
        anchorX:     make(0),
        anchorY:     make(0),
      },
    }
    // Load image to get actual dimensions
    const img = document.createElement('img')
    img.onload = () => {
      const w = img.naturalWidth  || 400
      const h = img.naturalHeight || 300
      const layer: AnimLayer = {
        ...newLayer,
        data: { type: 'image', assetId: file.id, width: w, height: h, storagePath: imgUrl } as unknown as AnimLayer['data'],
        properties: {
          ...newLayer.properties,
          positionX: make(comp.width  / 2 - w / 2),
          positionY: make(comp.height / 2 - h / 2),
        },
      }
      updateAnimData(d => ({ ...d, layers: [layer, ...d.layers] }))
      setSelectedLayerId(layerId)
    }
    img.onerror = () => {
      updateAnimData(d => ({ ...d, layers: [newLayer, ...d.layers] }))
      setSelectedLayerId(layerId)
    }
    // Persisted storagePath stays the bare URL; only the load is signed.
    void signedUrl(imgUrl).then(u => { img.src = u }).catch(() => { img.src = imgUrl })
  }, [updateAnimData, comp, t])

  const handleToggleVisible = useCallback((layerId: string) => {
    updateAnimData(d => ({
      ...d,
      layers: d.layers.map(l =>
        l.id === layerId ? { ...l, visible: !l.visible } : l
      ),
    }))
  }, [updateAnimData])

  const handleDeleteLayer = useCallback((layerId: string) => {
    updateAnimData(d => ({ ...d, layers: d.layers.filter(l => l.id !== layerId) }))
    if (selectedLayerId === layerId) setSelectedLayerId(null)
  }, [updateAnimData, selectedLayerId])

  // ── Layer reordering (drag and drop in the list) ──────────────
  const dragLayerRef = useRef<string | null>(null)
  const [dragOverLayer, setDragOverLayer] = useState<string | null>(null)
  const handleReorderLayer = useCallback((dragId: string, targetId: string, after: boolean) => {
    if (dragId === targetId) return
    updateAnimData(d => {
      const arr = [...d.layers]
      const from = arr.findIndex(l => l.id === dragId)
      if (from < 0) return d
      const [moved] = arr.splice(from, 1)
      let to = arr.findIndex(l => l.id === targetId)
      if (to < 0) return d
      if (after) to += 1
      arr.splice(to, 0, moved)
      return { ...d, layers: arr }
    })
  }, [updateAnimData])

  const duplicateLayer = useCallback((layerId: string) => {
    updateAnimData(d => {
      const idx = d.layers.findIndex(l => l.id === layerId)
      if (idx < 0) return d
      const copy = { ...structuredClone(d.layers[idx]), id: uid(), name: `${d.layers[idx].name} copy` }
      const arr = [...d.layers]; arr.splice(idx, 0, copy)
      return { ...d, layers: arr }
    })
  }, [updateAnimData])

  const moveLayer = useCallback((layerId: string, dir: -1 | 1) => {
    updateAnimData(d => {
      const i = d.layers.findIndex(l => l.id === layerId)
      const j = i + dir
      if (i < 0 || j < 0 || j >= d.layers.length) return d
      const arr = [...d.layers];[arr[i], arr[j]] = [arr[j], arr[i]]
      return { ...d, layers: arr }
    })
  }, [updateAnimData])

  // ── Menu contextuel (clic droit sur un calque) ─────────────────────────────
  const ctx = useContextMenu()
  const onLayerContextMenu = useCallback((e: React.MouseEvent, layer: AnimLayer) => {
    setSelectedLayerId(layer.id)
    const idx = animData?.layers.findIndex(l => l.id === layer.id) ?? -1
    const last = (animData?.layers.length ?? 1) - 1
    const items: CtxItem[] = [
      { label: t('apex_duplicate'), onClick: () => duplicateLayer(layer.id), shortcut: 'Ctrl+D' },
      { label: layer.visible ? t('vertex_ctx_hide') : t('vertex_ctx_show'), onClick: () => handleToggleVisible(layer.id) },
      'sep',
      { label: t('keyframe_move_up'),   onClick: () => moveLayer(layer.id, -1), disabled: idx <= 0 },
      { label: t('keyframe_move_down'), onClick: () => moveLayer(layer.id, 1),  disabled: idx >= last },
      'sep',
      { label: t('layer_delete'), onClick: () => handleDeleteLayer(layer.id), danger: true, shortcut: 'Suppr' },
    ]
    ctx.open(e, items)
  }, [ctx, t, animData, duplicateLayer, moveLayer, handleToggleVisible, handleDeleteLayer])

  // ── Direct editing on the scene (select / move / create) ───────
  const stageDrag = useRef<{ id: string; sx: number; sy: number; ox: number; oy: number; moved: boolean } | null>(null)

  // Writes positionX/Y without saving (during drag); creates a keyframe if
  // the property is already animated or auto-key is on, otherwise a static value.
  const setPosNoSave = useCallback((layerId: string, x: number, y: number) => {
    setAnimData(prev => {
      if (!prev) return prev
      const setP = (prop: AnimProperty<number>, val: number): AnimProperty<number> => {
        if (prop.keyframes.length > 0 || autoKey) {
          const i = prop.keyframes.findIndex(k => k.frame === frame)
          const kfs = i >= 0
            ? prop.keyframes.map((k, j) => j === i ? { ...k, value: val } : k)
            : [...prop.keyframes, { id: uid(), frame, value: val, interpolation: 'bezier' as const, easing: { type: 'cubic-bezier' as const, cx1: .42, cy1: 0, cx2: .58, cy2: 1 }, handleIn: { x: 0, y: 0 }, handleOut: { x: 0, y: 0 } }].sort((a, b) => a.frame - b.frame)
          return { ...prop, keyframes: kfs }
        }
        return { ...prop, staticValue: val }
      }
      return { ...prev, layers: prev.layers.map(l => l.id === layerId
        ? { ...l, properties: { ...l.properties, positionX: setP(l.properties.positionX, x), positionY: setP(l.properties.positionY, y) } }
        : l) }
    })
  }, [autoKey, frame])

  // Writes several numeric properties (auto-key aware) without saving -
  // for resizing (scaleX/scaleY + positionX/positionY).
  const setLayerNums = useCallback((layerId: string, props: Partial<Record<keyof AnimLayer['properties'], number>>) => {
    setAnimData(prev => {
      if (!prev) return prev
      const setP = (prop: AnimProperty<number>, val: number): AnimProperty<number> => {
        if (prop.keyframes.length > 0 || autoKey) {
          const i = prop.keyframes.findIndex(k => k.frame === frame)
          const kfs = i >= 0
            ? prop.keyframes.map((k, j) => j === i ? { ...k, value: val } : k)
            : [...prop.keyframes, { id: uid(), frame, value: val, interpolation: 'bezier' as const, easing: { type: 'cubic-bezier' as const, cx1: .42, cy1: 0, cx2: .58, cy2: 1 }, handleIn: { x: 0, y: 0 }, handleOut: { x: 0, y: 0 } }].sort((a, b) => a.frame - b.frame)
          return { ...prop, keyframes: kfs }
        }
        return { ...prop, staticValue: val }
      }
      return { ...prev, layers: prev.layers.map(l => {
        if (l.id !== layerId) return l
        const np = { ...l.properties }
        const npRec = np as unknown as Record<string, AnimProperty<number> | undefined>
        for (const [k, v] of Object.entries(props)) {
          if (typeof v !== 'number') continue
          const cur = npRec[k]
          if (cur) npRec[k] = setP(cur, v)
        }
        return { ...l, properties: np }
      }) }
    })
  }, [autoKey, frame])

  const createLayerAt = useCallback((kind: 'rectangle' | 'text', wx: number, wy: number) => {
    const lid = uid()
    const make = (v: number): AnimProperty<number> => ({ staticValue: v, keyframes: [] })
    const base = { id: lid, parentId: null, inPoint: 0, outPoint: comp.duration_frames, solo: false, locked: false, visible: true, blendMode: 'normal' as const, effects: [] }
    const layer: AnimLayer = kind === 'rectangle'
      ? { ...base, type: 'shape', name: t('keyframe_tool_rectangle'),
          data: { type: 'shape', shape: 'rect', width: 120, height: 120, cornerRadius: 0 } as unknown as AnimLayer['data'],
          properties: { positionX: make(wx - 60), positionY: make(wy - 60), rotation: make(0), scaleX: make(1), scaleY: make(1), opacity: make(100), anchorX: make(0), anchorY: make(0), fillColor: { staticValue: '#4a90e8', keyframes: [] } as AnimProperty<string>, strokeWidth: make(0), strokeColor: { staticValue: 'transparent', keyframes: [] } as AnimProperty<string> } }
      : { ...base, type: 'text', name: t('keyframe_tool_text'),
          data: { type: 'text', content: t('keyframe_default_text'), fontSize: 48, fontFamily: 'Inter', fontWeight: 700, textAlign: 'left' } as unknown as AnimLayer['data'],
          properties: { positionX: make(wx), positionY: make(wy), rotation: make(0), scaleX: make(1), scaleY: make(1), opacity: make(100), anchorX: make(0), anchorY: make(0), fillColor: { staticValue: '#ffffff', keyframes: [] } as AnimProperty<string>, fontSize: make(48) } }
    updateAnimData(d => ({ ...d, layers: [layer, ...d.layers] }))
    setSelectedLayerId(lid); setTool('select')
  }, [comp.duration_frames, updateAnimData, t])

  // Independent of zoom/pan: the scale is derived from the canvas's rendered rect.
  const worldFromEvent = useCallback((e: React.MouseEvent) => {
    const c = canvasRef.current!; const r = c.getBoundingClientRect()
    return { x: (e.clientX - r.left) * comp.width / r.width, y: (e.clientY - r.top) * comp.height / r.height }
  }, [comp.width, comp.height])

  const resizeDrag = useRef<{ id: string; handle: number; w: number; h: number; ax: number; ay: number; rot: number; sx0: number; sy0: number; owx: number; owy: number; moved: boolean } | null>(null)

  const onStageDown = useCallback((e: React.MouseEvent) => {
    // Pan: middle button (Space is not available, it is reserved for playback).
    if (e.button === 1) { e.preventDefault(); panDragRef.current = { x: e.clientX, y: e.clientY, px: viewPan.x, py: viewPan.y }; return }
    if (e.button !== 0 || !animData) return
    const { x, y } = worldFromEvent(e)
    if (tool === 'rectangle') { createLayerAt('rectangle', x, y); return }
    if (tool === 'text')      { createLayerAt('text', x, y); return }
    // Resize handle of the selected layer?
    if (selectedLayerId) {
      const sel = animData.layers.find(l => l.id === selectedLayerId && !l.locked && frame >= l.inPoint && frame < l.outPoint)
      if (sel) {
        const rect = canvasRef.current!.getBoundingClientRect()
        const tol = 11 * comp.width / rect.width
        const handles = kfHandleWorld(sel, frame)
        const hi = handles.findIndex(hp => Math.hypot(hp.x - x, hp.y - y) <= tol)
        if (hi >= 0) {
          const { w, h } = kfLayerSize(sel, frame)
          const Ol = kfHandleLocals(w, h)[KF_OPPOSITE[hi]]
          const Ow = kfLocalToWorld(sel, frame, Ol[0], Ol[1])
          resizeDrag.current = { id: sel.id, handle: hi, w, h,
            ax: kfNum(sel.properties.anchorX, frame), ay: kfNum(sel.properties.anchorY, frame),
            rot: kfNum(sel.properties.rotation, frame) * Math.PI / 180,
            sx0: kfNum(sel.properties.scaleX, frame, 1), sy0: kfNum(sel.properties.scaleY, frame, 1),
            owx: Ow.x, owy: Ow.y, moved: false }
          return
        }
      }
    }
    const hit = animData.layers.find(l => l.visible && !l.locked && frame >= l.inPoint && frame < l.outPoint && kfHitLayer(l, frame, x, y))
    if (hit) {
      setSelectedLayerId(hit.id)
      stageDrag.current = { id: hit.id, sx: x, sy: y, ox: kfNum(hit.properties.positionX, frame), oy: kfNum(hit.properties.positionY, frame), moved: false }
    } else setSelectedLayerId(null)
  }, [animData, frame, tool, worldFromEvent, createLayerAt, viewPan, selectedLayerId, comp.width])

  const onStageMove = useCallback((e: React.MouseEvent) => {
    const pd = panDragRef.current
    if (pd) { setViewPan({ x: pd.px + (e.clientX - pd.x), y: pd.py + (e.clientY - pd.y) }); return }
    const rz = resizeDrag.current
    if (rz) {
      const { x, y } = worldFromEvent(e); rz.moved = true
      const cosI = Math.cos(-rz.rot), sinI = Math.sin(-rz.rot)
      const dx = x - rz.owx, dy = y - rz.owy
      const lx = cosI * dx - sinI * dy, ly = sinI * dx + cosI * dy
      const locals = kfHandleLocals(rz.w, rz.h)
      const Hl = locals[rz.handle], Ol = locals[KF_OPPOSITE[rz.handle]]
      let nsx = Hl[0] !== Ol[0] ? lx / (Hl[0] - Ol[0]) : rz.sx0
      let nsy = Hl[1] !== Ol[1] ? ly / (Hl[1] - Ol[1]) : rz.sy0
      if (e.shiftKey && Hl[0] !== Ol[0] && Hl[1] !== Ol[1]) { const f = Math.max(Math.abs(nsx), Math.abs(nsy)); nsx = f; nsy = f }
      nsx = Math.max(0.02, nsx); nsy = Math.max(0.02, nsy)
      const c = Math.cos(rz.rot), s = Math.sin(rz.rot)
      const ox = nsx * (Ol[0] - rz.ax), oy = nsy * (Ol[1] - rz.ay)
      setLayerNums(rz.id, { scaleX: nsx, scaleY: nsy, positionX: rz.owx - (c * ox - s * oy), positionY: rz.owy - (s * ox + c * oy) })
      return
    }
    const d = stageDrag.current; if (!d) return
    const { x, y } = worldFromEvent(e)
    d.moved = true
    setPosNoSave(d.id, d.ox + (x - d.sx), d.oy + (y - d.sy))
  }, [worldFromEvent, setPosNoSave, setLayerNums])

  const onStageUp = useCallback(() => {
    panDragRef.current = null
    if (stageDrag.current?.moved || resizeDrag.current?.moved) setAnimData(prev => { if (prev) saveMut.mutate(prev); return prev })
    stageDrag.current = null
    resizeDrag.current = null
  }, [saveMut])

  const handleExportLottie = () => {
    if (id) void downloadSignedUrl(keyframeApi.exportLottie(id), 'animation.json')
  }

  // ── Video export (frame-by-frame → MP4, deterministic) ──────────────────────
  const [showExport, setShowExport]     = useState(false)
  const [videoProgress, setVideoProgress] = useState<number | null>(null)
  const exportVideo = useCallback(async () => {
    if (!animData) return
    setVideoProgress(0)
    try {
      // Preload + decode every image (cels + image layers) so frames render sync.
      const srcs = new Set<string>()
      for (const l of animData.layers) {
        if (l.data.type === 'paint') Object.values(l.data.frames).forEach(s => { if (s) srcs.add(s) })
        else if (l.data.type === 'image' || l.data.type === 'vector') { const s = (l.data as { storagePath?: string }).storagePath; if (s) srcs.add(s) }
      }
      const imgs = new Map<string, HTMLImageElement>()
      await Promise.all([...srcs].map(async s => { const img = new Image(); img.src = await signedUrl(s); try { await img.decode() } catch { /* */ } imgs.set(s, img) }))
      const w = comp.width, h = comp.height
      const c = document.createElement('canvas')
      const renderer = new SceneRenderer(c, w, h, 1)
      renderer.setImages(imgs)
      const blob = await exportFramesToMp4({
        width: w, height: h, fps: comp.fps, frameCount: comp.duration_frames,
        getFrame: (f) => { renderer.render(animData, f, comp.background); return c },
        onProgress: p => setVideoProgress(p),
      })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a'); a.href = url
      a.download = `${(titleDraft || 'animation').replace(/[/\\?%*:|"<>]/g, '-')}.mp4`
      document.body.appendChild(a); a.click(); a.remove()
      setTimeout(() => URL.revokeObjectURL(url), 5000)
      setShowExport(false)
    } catch (e) { console.error('video export failed', e) }
    setVideoProgress(null)
  }, [animData, comp, titleDraft]) // eslint-disable-line react-hooks/exhaustive-deps

  // ── Keyboard shortcuts ────────────────────────────────────────────────────
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tgt = e.target as HTMLElement | null
      if (!tgt || ['INPUT', 'TEXTAREA', 'SELECT'].includes(tgt.tagName) || tgt.isContentEditable || drawState) return
      const mod = e.ctrlKey || e.metaKey
      // Delete removes the selected layer, exactly like the layer context-menu entry.
      if (e.key === 'Delete' && !mod && selectedLayerId && !showExport) { e.preventDefault(); handleDeleteLayer(selectedLayerId); return }
      if (mod && e.key.toLowerCase() === 'z' && !e.shiftKey) { e.preventDefault(); undoAnim(); return }
      if (mod && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) { e.preventDefault(); redoAnim(); return }
      if (e.code === 'Space') { e.preventDefault(); handlePlayPause() }
      if (e.code === 'Home')  { setFrame(0) }
      if (e.code === 'End')   { setFrame(comp.duration_frames - 1) }
      if (e.code === 'Comma') { setFrame(f => Math.max(0, f - 1)) }
      if (e.code === 'Period'){ setFrame(f => Math.min(comp.duration_frames - 1, f + 1)) }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [comp.duration_frames, handlePlayPause, undoAnim, redoAnim, drawState, selectedLayerId, handleDeleteLayer, showExport])

  // ─────────────────────────────────────────────────────────────────────────
  if (isLoading || !animData) {
    return (
      <div className="h-full flex items-center justify-center" style={{ background: '#111' }}>
        <p className="text-sm" style={{ color: '#7a7a7a' }}>{t('common_loading')}</p>
      </div>
    )
  }

  const tlContentWidth = comp.duration_frames * PX_PER_FRAME

  const keyframePanels = {
    properties: { label: t('keyframe_properties_caps'), render: () => (
      <div className="flex flex-col h-full">
          <div className="flex items-center justify-between px-2 h-8 border-b flex-shrink-0"
               style={{ borderColor: '#2a2a2a' }}>
            <span className="text-[10px] font-medium" style={{ color: '#9e9e9e' }}>{t('keyframe_properties_caps')}</span>
            <button onClick={handleAddLayer} title={t('keyframe_add_layer')}
                    className="w-5 h-5 flex items-center justify-center rounded"
                    style={{ color: '#9e9e9e' }}
                    onMouseEnter={e => (e.currentTarget.style.color = '#e0e0e0')}
                    onMouseLeave={e => (e.currentTarget.style.color = '#9e9e9e')}>
              <Plus size={12} />
            </button>
          </div>
          <div className="flex-1 overflow-hidden">
            <PropertiesPanel
              layer={selectedLayer}
              frame={frame}
              onUpdateProp={handleUpdateProp}
              onToggleKeyframe={handleToggleKeyframe}
            />
          </div>
      </div>
    ) },
  }

  // Inline frame-by-frame editor: the REAL Apex/Layer editor embedded over the
  // Keyframe stage region - Keyframe's topbar, transport, tool rail and timeline
  // stay visible so you draw the current frame in context.
  const drawEmbed = (() => {
    if (!drawState) return null
    const layer = animData.layers.find(l => l.id === drawState.layerId)
    const data = layer && layer.data.type === 'paint' ? layer.data : null
    if (!data) return null
    const fk = String(frame)
    return (
      <div className="absolute inset-0" style={{ zIndex: 50, background: '#141414' }}>
        <Suspense fallback={<div className="h-full flex items-center justify-center text-sm" style={{ color: '#888' }}>{t('common_loading')}</div>}>
          {drawState.kind === 'vector' && (
            <ApexEditor embed={{
              width: comp.width, height: comp.height,
              initialData: data.vframes?.[fk] ?? null,
              title: `${t('keyframe_frame', { defaultValue: 'Image' })} ${frame}`,
              onCommit: commitVector,
              onClose: () => setDrawState(null),
            }} />
          )}
          {drawState.kind === 'raster' && (
            <LayerEditor embed={{
              width: comp.width, height: comp.height,
              initial: data.frames?.[fk] ?? null,
              title: `${t('keyframe_frame', { defaultValue: 'Image' })} ${frame}`,
              onCommit: commitRaster,
              onClose: () => setDrawState(null),
            }} />
          )}
        </Suspense>
      </div>
    )
  })()

  return (
    <>
    {showExport && (
      <div className="fixed inset-0 flex items-center justify-center" style={{ zIndex: 2147483001, background: 'rgba(0,0,0,0.6)' }}
           onClick={videoProgress == null ? () => setShowExport(false) : undefined}>
        <div className="rounded-xl border w-96 p-6" style={{ background: '#1a1a1a', borderColor: '#333', color: '#e0e0e0' }} onClick={e => e.stopPropagation()}>
          <h2 className="text-base font-semibold mb-1">{t('keyframe_export_title', { defaultValue: 'Exporter l\'animation' })}</h2>
          <p className="text-xs mb-4" style={{ color: '#9e9e9e' }}>{comp.width}×{comp.height} · {comp.fps} fps · {comp.duration_frames} {t('keyframe_frames', { defaultValue: 'images' })}</p>
          {videoProgress != null ? (
            <div className="mb-2">
              <div className="h-2 rounded-full overflow-hidden" style={{ background: '#2a2a2a' }}>
                <div className="h-full" style={{ width: `${Math.round(videoProgress * 100)}%`, background: C.accent, transition: 'width .1s' }} />
              </div>
              <p className="text-xs mt-1" style={{ color: '#9e9e9e' }}>{t('keyframe_export_rendering', { defaultValue: 'Rendu…' })} {Math.round(videoProgress * 100)}%</p>
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              <button onClick={exportVideo} disabled={!webCodecsAvailable()}
                      className="flex items-center justify-center gap-2 h-9 rounded-lg text-sm font-medium disabled:opacity-40"
                      style={{ background: C.accent, color: '#fff' }}>
                <Download size={14} /> {t('keyframe_export_mp4', { defaultValue: 'Vidéo MP4 (H.264)' })}
              </button>
              <button onClick={() => { handleExportLottie(); setShowExport(false) }}
                      className="flex items-center justify-center gap-2 h-9 rounded-lg text-sm border"
                      style={{ borderColor: '#3a3a3a', color: '#e0e0e0' }}>
                {t('keyframe_export_lottie', { defaultValue: 'Lottie JSON' })}
              </button>
              {!webCodecsAvailable() && <p className="text-[11px]" style={{ color: '#9e9e9e' }}>{t('keyframe_export_unsupported', { defaultValue: 'Export vidéo non supporté par ce navigateur.' })}</p>}
              <button onClick={() => setShowExport(false)} className="text-xs mt-1" style={{ color: '#9e9e9e' }}>{t('common_cancel', { defaultValue: 'Annuler' })}</button>
            </div>
          )}
        </div>
      </div>
    )}
    <EditorShell theme={C}
      chromeless
      topbarHeight={64}
      onBack={() => navigate('/paintsharp/keyframe')}
      title={titleDraft}
      onTitleChange={setTitleDraft}
      onTitleCommit={commitTitle}
      titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
      subtitle="Keyframe"
      docInfo={`${comp.width}×${comp.height} · ${comp.fps}fps`}
      onDelete={() => trashMut.mutate()}
      deleteTitle={t('keyframe_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
      deleteConfirm={{
        title: t('keyframe_delete_confirm_title', { defaultValue: 'Supprimer cette animation ?' }),
        message: t('keyframe_delete_confirm_msg', { defaultValue: 'L\'animation sera déplacée dans la corbeille.' }),
        confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
        variant: 'danger',
      }}
      menus={paintsharpMenus(t, {
        onSave:   () => saveMut.mutate(animData),
        onExport: () => setShowExport(true), exportLabel: t('common_export'),
        onClose:  () => navigate('/paintsharp/keyframe'),
        onUndo:   undoAnim, onRedo: redoAnim,
      })}
      topbarActions={
        <button onClick={() => setShowExport(true)} className="flex items-center gap-1.5 h-6 px-2.5 text-white text-[10px] rounded" style={{ background: C.accent }}>
          <Download size={11} />{t('common_export')}
        </button>
      }
      optionsBar={<>
        <TransportBar frame={frame} totalFrames={comp.duration_frames} fps={comp.fps} isPlaying={isPlaying} looping={looping}
          onFrameChange={f => { setIsPlaying(false); setFrame(Math.max(0, Math.min(comp.duration_frames - 1, f))) }}
          onPlayPause={handlePlayPause} onFpsChange={fps => setComp(c => ({ ...c, fps }))} onToggleLoop={() => setLooping(l => !l)} />
        <div className="flex-1" />
        <button onClick={undoAnim} disabled={!histRef.current.past.length} title="Ctrl+Z"
                className="h-6 w-6 flex items-center justify-center rounded disabled:opacity-30" style={{ color: '#9e9e9e' }}><Undo2 size={13} /></button>
        <button onClick={redoAnim} disabled={!histRef.current.future.length} title="Ctrl+Y"
                className="h-6 w-6 flex items-center justify-center rounded disabled:opacity-30" style={{ color: '#9e9e9e' }}><Redo2 size={13} /></button>
        <button onClick={() => setAutoKey(a => !a)} title={t('keyframe_autokey')}
                className="flex items-center gap-1 h-6 px-2 rounded text-[10px]"
                style={{ background: autoKey ? '#e8824a22' : 'transparent', color: autoKey ? '#e8824a' : '#9e9e9e', border: `1px solid ${autoKey ? '#e8824a' : '#3a3a3a'}` }}>
          <span style={{ fontSize: 11 }}>◆</span> {t('keyframe_autokey')}
        </button>
        <button onClick={() => setOnion(o => !o)} title={t('keyframe_onion')}
                className="flex items-center gap-1 h-6 px-2 rounded text-[10px]"
                style={{ background: onion ? '#e8824a22' : 'transparent', color: onion ? '#e8824a' : '#9e9e9e', border: `1px solid ${onion ? '#e8824a' : '#3a3a3a'}` }}>
          <Layers size={11} /> {t('keyframe_onion')}
        </button>
      </>}
      toolRail={<>          {([
            { Icon: MousePointer, title: t('keyframe_tool_select'),    onClick: () => setTool('select'),    active: tool === 'select' },
            { Icon: Square,       title: t('keyframe_tool_rectangle'), onClick: () => setTool('rectangle'), active: tool === 'rectangle' },
            { Icon: Type,         title: t('keyframe_tool_text'),      onClick: () => setTool('text'),      active: tool === 'text' },
            { Icon: ImageIcon,    title: t('keyframe_import_image'),   onClick: handleImportImage,          active: false },
            { Icon: Brush,        title: t('keyframe_draw_raster', { defaultValue: 'Dessiner cette image (raster)' }), onClick: () => openDraw('raster'), active: false },
            { Icon: PenTool,      title: t('keyframe_draw_vector', { defaultValue: 'Dessiner cette image (vecteur)' }), onClick: () => openDraw('vector'), active: false },
          ] as { Icon: React.ComponentType<{ size?: number }>; title: string; onClick: () => void; active: boolean }[]).map(({ Icon, title, onClick, active }) => (
            <button key={title} title={title}
                    className="w-7 h-7 flex items-center justify-center rounded transition-colors"
                    style={{ color: active ? '#e8824a' : '#9e9e9e', background: active ? '#e8824a22' : 'transparent' }}
                    onClick={onClick}
                    onMouseEnter={e => { if (!active) e.currentTarget.style.background = '#2a2a2a' }}
                    onMouseLeave={e => { if (!active) e.currentTarget.style.background = 'transparent' }}>
              <Icon size={14} />
            </button>
          ))}</>}
      bottomBar={
      <div className="flex-shrink-0 border-t" style={{ borderColor: '#333', height: 280 }}>
        <div className="flex h-full flex-col">

          {/* Timeline top row */}
          <div className="flex border-b flex-shrink-0" style={{ borderColor: '#333', height: 28 }}>
            {/* Layer list header */}
            <div className="flex items-center justify-between px-2 flex-shrink-0 border-r"
                 style={{ width: 200, background: '#252525', borderColor: '#333' }}>
              <div className="flex items-center gap-1">
                <button onClick={handleAddLayer} className="text-[#7a7a7a] hover:text-[#e0e0e0]">
                  <Plus size={11} />
                </button>
                <span className="text-[10px]" style={{ color: '#7a7a7a' }}>{t('keyframe_layers')}</span>
              </div>
              <div className="flex items-center gap-0.5">
                <button onClick={() => setTlZoom(z => Math.max(0.25, z / 1.5))}
                        className="w-5 h-5 flex items-center justify-center text-[#7a7a7a] hover:text-[#e0e0e0]">
                  <ZoomOut size={10} />
                </button>
                <button onClick={() => setTlZoom(z => Math.min(8, z * 1.5))}
                        className="w-5 h-5 flex items-center justify-center text-[#7a7a7a] hover:text-[#e0e0e0]">
                  <ZoomIn size={10} />
                </button>
              </div>
            </div>

            {/* Ruler */}
            <div className="flex-1 overflow-hidden relative">
              <TimelineRuler
                duration={comp.duration_frames}
                fps={comp.fps}
                pxPerFrame={PX_PER_FRAME}
                scrollX={tlScrollX}
                onScrub={f => { setIsPlaying(false); setFrame(f) }}
              />
              <Playhead frame={frame} pxPerFrame={PX_PER_FRAME} scrollX={tlScrollX} height={280} />
            </div>
          </div>

          {/* Timeline body */}
          <div className="flex flex-1 overflow-hidden">
            {/* Layer list */}
            <div
              ref={layerListRef}
              className="flex-shrink-0 overflow-y-hidden border-r select-none"
              style={{ width: 200, background: '#1e1e1e', borderColor: '#333' }}
              onScroll={syncScrollLeft}
            >
              {animData.layers.map(layer => {
                const isExpanded = expandedLayers.has(layer.id)
                const isSelected = selectedLayerId === layer.id
                return (
                  <div key={layer.id}>
                    {/* Layer header row */}
                    <div
                      draggable
                      onDragStart={(e) => { dragLayerRef.current = layer.id; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', layer.id) }}
                      onDragOver={(e) => { const dg = dragLayerRef.current; if (!dg || dg === layer.id) return; e.preventDefault(); setDragOverLayer(layer.id) }}
                      onDragLeave={() => setDragOverLayer(p => p === layer.id ? null : p)}
                      onDrop={(e) => { e.preventDefault(); const dg = e.dataTransfer.getData('text/plain') || dragLayerRef.current
                        if (dg && dg !== layer.id) { const r = e.currentTarget.getBoundingClientRect(); handleReorderLayer(dg, layer.id, (e.clientY - r.top) > r.height / 2) }
                        dragLayerRef.current = null; setDragOverLayer(null) }}
                      onDragEnd={() => { dragLayerRef.current = null; setDragOverLayer(null) }}
                      onContextMenu={(e) => onLayerContextMenu(e, layer)}
                      className="flex items-center h-8 px-1 gap-1 cursor-pointer border-b"
                      style={{
                        background:   isSelected ? '#283040' : 'transparent',
                        borderColor:  '#2a2a2a',
                        boxShadow:    dragOverLayer === layer.id ? 'inset 0 -2px 0 #e8824a' : undefined,
                      }}
                      onClick={() => setSelectedLayerId(layer.id)}
                    >
                      <GripVertical size={10} className="flex-shrink-0 opacity-40" style={{ color: '#7a7a7a', cursor: 'grab' }} />
                      <button
                        onClick={(e) => { e.stopPropagation(); setExpandedLayers(s => { const n = new Set(s); n.has(layer.id) ? n.delete(layer.id) : n.add(layer.id); return n }) }}
                        className="w-4 h-4 flex items-center justify-center flex-shrink-0"
                        style={{ color: '#7a7a7a' }}
                      >
                        {isExpanded ? <ChevronDown size={10} /> : <ChevronRightIcon size={10} />}
                      </button>
                      <span className="text-[10px] flex-1 truncate" style={{ color: isSelected ? '#e0e0e0' : '#b0b0b0' }}>
                        {layer.name}
                      </span>
                      <button
                        onClick={(e) => { e.stopPropagation(); handleToggleVisible(layer.id) }}
                        className="w-4 h-4 flex items-center justify-center flex-shrink-0"
                        style={{ color: layer.visible ? '#7a7a7a' : '#3a3a3a' }}
                      >
                        {layer.visible ? <Eye size={10} /> : <EyeOff size={10} />}
                      </button>
                      <button
                        onClick={(e) => { e.stopPropagation(); handleDeleteLayer(layer.id) }}
                        className="w-4 h-4 flex items-center justify-center flex-shrink-0 opacity-0 group-hover:opacity-100"
                        style={{ color: '#7a7a7a' }}
                        onMouseEnter={e => (e.currentTarget.style.color = '#e84a4a')}
                        onMouseLeave={e => (e.currentTarget.style.color = '#7a7a7a')}
                      >
                        <Trash2 size={10} />
                      </button>
                    </div>
                    {/* Property rows */}
                    {isExpanded && PROP_KEYS.map(({ key, labelKey }) => {
                      const prop = layer.properties[key] as AnimProperty<number> | undefined
                      if (!prop) return null
                      return (
                        <div key={key}
                             className="flex items-center h-7 pl-6 pr-1 border-b"
                             style={{ borderColor: '#2a2a2a', background: '#181818' }}>
                          <span className="text-[10px] truncate" style={{ color: '#7a7a7a' }}>{t(labelKey)}</span>
                        </div>
                      )
                    })}
                  </div>
                )
              })}
            </div>

            {/* Keyframe tracks */}
            <div
              ref={tlBodyRef}
              className="flex-1 overflow-auto relative"
              onScroll={syncScroll}
            >
              <div style={{ width: Math.max(tlContentWidth, 800), minHeight: '100%', position: 'relative' }}>
                {animData.layers.map(layer => (
                  <LayerTrackRow
                    key={layer.id}
                    layer={layer}
                    pxPerFrame={PX_PER_FRAME}
                    duration={comp.duration_frames}
                    selectedKfIds={selectedKfIds}
                    expanded={expandedLayers.has(layer.id)}
                    onSelect={selectKf}
                    onMove={handleKfMove}
                  />
                ))}
              </div>
            </div>
          </div>

          {/* Graph editor */}
          <GraphEditor
            kf={firstSelectedKf}
            onApplyPreset={handleApplyEasingPreset}
          />
        </div>
      </div>
      }>
      <div className="relative flex flex-1 min-w-0 min-h-0">
      {drawEmbed}
      <DockArea theme={C} storageKey="kubuno:paintsharp:keyframeDockLayout" viewportBg="#141414"
        defaultArrangement={{ right: [['properties']] }} panels={keyframePanels}>
        <div
          ref={containerRef}
          className="w-full h-full flex items-center justify-center overflow-hidden"
          style={{ background: '#141414' }}
        >
          <div style={{ transform: `translate(${viewPan.x}px, ${viewPan.y}px) scale(${sceneScale * viewZoom})`, transformOrigin: 'center center' }}>
            <canvas
              ref={canvasRef}
              onMouseDown={onStageDown}
              onMouseMove={onStageMove}
              onMouseUp={onStageUp}
              onMouseLeave={onStageUp}
              style={{
                display:   'block',
                boxShadow: '0 4px 32px rgba(0,0,0,0.8)',
                cursor:    tool === 'select' ? 'default' : 'crosshair',
              }}
            />
          </div>
          {/* Zoom controls (Layer-style) */}
          <div className="absolute bottom-3 right-3 flex items-center gap-1 px-1.5 py-1 rounded-lg"
               style={{ background: 'rgba(0,0,0,0.6)', border: '1px solid #333' }}>
            <button onClick={() => zoomAt(1 / 1.2)} className="w-6 h-6 flex items-center justify-center rounded text-[#b0b0b0] hover:bg-white/10"><ZoomOut size={13} /></button>
            <button onClick={resetView} className="px-1.5 text-[10px] font-mono text-[#b0b0b0] hover:text-white" title={t('keyframe_zoom_reset')}>{Math.round(viewZoom * 100)}%</button>
            <button onClick={() => zoomAt(1.2)} className="w-6 h-6 flex items-center justify-center rounded text-[#b0b0b0] hover:bg-white/10"><ZoomIn size={13} /></button>
          </div>
        </div>
      </DockArea>
      </div>
      {ctx.menu}
    </EditorShell>
    </>
  )
}