// FontEditor - the PaintSharp type-design sub-editor (FontForge/Glyphr-style):
// a glyph overview grid, a Bézier glyph editor with vertical metrics and
// draggable advance width, kerning pairs, a live text preview and OTF export.
// Same UI/UX shell as Apex: EditorShell + DockArea + tool rail + options bar.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useParams, useNavigate } from 'react-router-dom'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { fontApi, type FontContour, type FontData, type FontGlyph, type FontGlyphPoint } from '../api'
import type { FontFileFormat } from './fontFormats'
import { EditorShell, DockArea } from '../ui'
import { useDebouncedAutosave } from '../shared/useAutosave'
import {
  buildGlyphPath, contoursBounds, countDrawnGlyphs, defaultAdvance, reverseContour,
  simplifyContour, smoothContour,
} from './fontGeometry'
import { C, Tool, CanvasState, cloneFont, MetricKey, clampMetric, DragState } from './editor/constants'
import { renderFontEditor } from './editor/renderFontEditor'
import { buildFontPanels } from './editor/fontPanels'
import { useCanvasRender } from './editor/useCanvasRender'
import { useFontContextMenus } from './editor/useContextMenus'
import { useHitTesting } from './editor/useHitTesting'
import { useGlyphOps } from './editor/useGlyphOps'






// ── Main editor page ────────────────────────────────────────────────────────────
export default function FontEditorPage() {
  const { t } = useTranslation('paintsharp')
  const { id: projectId } = useParams<{ id: string }>()
  const navigate = useNavigate()
  const qc = useQueryClient()

  const { data: project } = useQuery({
    queryKey: ['font-project', projectId],
    queryFn:  () => fontApi.getProject(projectId!).then(r => r.data),
    enabled:  !!projectId,
  })

  // ── Document state ────────────────────────────────────────────────────────────
  const [font, setFont] = useState<FontData | null>(null)
  const loadedRef = useRef(false)
  useEffect(() => {
    if (project?.data && !loadedRef.current) {
      loadedRef.current = true
      setFont(project.data)
    }
  }, [project])

  // ── Title / star / trash (standard WorkspaceShell wiring, as in Apex) ─────────
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (project?.title != null) setTitleDraft(project.title) }, [project?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => fontApi.updateProject(projectId!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['font-project', projectId] }) },
  })
  const starMut = useMutation({
    mutationFn: (is_starred: boolean) => fontApi.updateProject(projectId!, { is_starred }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['font-project', projectId] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => fontApi.trashProject(projectId!),
    onSuccess: () => { navigate('/paintsharp/fonteditor') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== project?.title) renameMut.mutate(v)
    else if (!v && project?.title) setTitleDraft(project.title)
  }

  // ── Editor state ──────────────────────────────────────────────────────────────
  const [view, setView] = useState<'grid' | number>('grid')
  const [openTabs, setOpenTabs] = useState<number[]>([])
  const [tool, setTool] = useState<Tool>('select')
  const [cs, setCs] = useState<CanvasState>({ zoom: 0.4, panX: 120, panY: 420 })
  const [sel, setSel] = useState<{ contours: number[]; points: string[] }>({ contours: [], points: [] })
  const [penPts, setPenPts] = useState<FontGlyphPoint[] | null>(null)
  const [penMouse, setPenMouse] = useState<[number, number] | null>(null)
  const [marquee, setMarquee] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null)
  const [shapeDraft, setShapeDraft] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null)
  const [pencilPts, setPencilPts] = useState<[number, number][] | null>(null)
  // The freehand samples are ALSO mirrored in a ref: pointerup needs the full
  // trace even if React hasn't re-rendered the last few pointermoves yet.
  const pencilPtsRef = useRef<[number, number][] | null>(null)
  useEffect(() => { pencilPtsRef.current = pencilPts }, [pencilPts])
  const [showFill, setShowFill] = useState(true)
  const [showGrid, setShowGrid] = useState(false)
  const [snapOn, setSnapOn] = useState(true)
  const [exportNote, setExportNote] = useState<string | null>(null)
  // Guide (metric line / advance line) hovered or being dragged - drives the
  // highlight and the resize cursor.
  const [hotGuide, setHotGuide] = useState<MetricKey | 'advance' | null>(null)

  const canvasRef = useRef<HTMLCanvasElement>(null)
  const dragRef = useRef<DragState | null>(null)
  const clipboardRef = useRef<FontContour[] | null>(null)
  const historyRef = useRef<{ undo: string[]; redo: string[] }>({ undo: [], redo: [] })
  const spaceRef = useRef(false)

  // Mirrors kept in refs for pointer handlers.
  const fontRef = useRef(font);       useEffect(() => { fontRef.current = font }, [font])
  const csRef = useRef(cs);           useEffect(() => { csRef.current = cs }, [cs])
  const toolRef = useRef(tool);       useEffect(() => { toolRef.current = tool }, [tool])
  const selRef = useRef(sel);         useEffect(() => { selRef.current = sel }, [sel])
  const viewRef = useRef(view);       useEffect(() => { viewRef.current = view }, [view])
  const penRef = useRef(penPts);      useEffect(() => { penRef.current = penPts }, [penPts])
  const snapRef = useRef(snapOn);     useEffect(() => { snapRef.current = snapOn }, [snapOn])

  const cp = typeof view === 'number' ? view : null
  const glyph: FontGlyph | null = font && cp != null ? font.glyphs[String(cp)] ?? null : null
  const advance = glyph?.advance ?? (font && cp != null ? defaultAdvance(font, cp) : 600)
  const advanceRef = useRef(advance); useEffect(() => { advanceRef.current = advance }, [advance])

  // ── History / commit ──────────────────────────────────────────────────────────
  const pushHistory = useCallback((snapshotJson: string) => {
    const h = historyRef.current
    h.undo.push(snapshotJson)
    if (h.undo.length > 100) h.undo.shift()
    h.redo = []
  }, [])

  const commit = useCallback((mut: (f: FontData) => void) => {
    setFont(prev => {
      if (!prev) return prev
      pushHistory(JSON.stringify(prev))
      const next = cloneFont(prev)
      mut(next)
      return next
    })
  }, [pushHistory])

  const undo = useCallback(() => {
    const h = historyRef.current
    const snap = h.undo.pop()
    if (!snap || !fontRef.current) return
    h.redo.push(JSON.stringify(fontRef.current))
    setFont(JSON.parse(snap) as FontData)
    setSel({ contours: [], points: [] })
  }, [])

  const redo = useCallback(() => {
    const h = historyRef.current
    const snap = h.redo.pop()
    if (!snap || !fontRef.current) return
    h.undo.push(JSON.stringify(fontRef.current))
    setFont(JSON.parse(snap) as FontData)
    setSel({ contours: [], points: [] })
  }, [])

  const ensureGlyph = useCallback((f: FontData, code: number): FontGlyph => {
    const key = String(code)
    if (!f.glyphs[key]) f.glyphs[key] = { unicode: code, advance: defaultAdvance(f, code), contours: [] }
    return f.glyphs[key]
  }, [])

  // ── Autosave (debounced) + thumbnail ──────────────────────────────────────────
  const saveMut = useMutation({
    mutationFn: (data: FontData) => fontApi.saveData(projectId!, data, countDrawnGlyphs(data)),
  })
  const lastThumbRef = useRef(0)
  const regenThumbnail = useCallback((data: FontData) => {
    if (!projectId) return
    const now = Date.now()
    if (now - lastThumbRef.current < 8000) return
    lastThumbRef.current = now
    const w = 320, h = 180
    const canvas = document.createElement('canvas')
    canvas.width = w; canvas.height = h
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.fillStyle = '#1e1e1e'
    ctx.fillRect(0, 0, w, h)
    const drawnCps = Object.values(data.glyphs).filter(g => g.contours.length > 0)
      .sort((a, b) => a.unicode - b.unicode).slice(0, 6)
    if (!drawnCps.length) return
    const upem = data.unitsPerEm || 1000
    const scale = 110 / upem
    const total = drawnCps.reduce((s, g) => s + (g.advance ?? upem * 0.5) * scale, 0)
    let pen = Math.max(12, (w - total) / 2)
    const baseline = h * 0.72
    for (const g of drawnCps) {
      const path = buildGlyphPath(g.contours, (x, y) => [pen + x * scale, baseline - y * scale])
      ctx.fillStyle = '#d6d6d6'
      ctx.fill(path, 'evenodd')
      pen += (g.advance ?? upem * 0.5) * scale
    }
    fontApi.updateProject(projectId, { thumbnail_path: canvas.toDataURL('image/png') }).catch(() => {})
  }, [projectId])

  const flushSave = useDebouncedAutosave(font, !!font && !!projectId, (data) => {
    if (!data) return
    saveMut.mutate(data)
    regenThumbnail(data)
  }, 1500)

  const saveNow = useCallback(() => {
    if (fontRef.current && projectId) {
      saveMut.mutate(fontRef.current)
      regenThumbnail(fontRef.current)
    }
  }, [projectId, regenThumbnail]) // eslint-disable-line react-hooks/exhaustive-deps

  // ── Coordinate mapping ────────────────────────────────────────────────────────
  const toScreen = useCallback((x: number, y: number, c: CanvasState = csRef.current): [number, number] =>
    [c.panX + x * c.zoom, c.panY - y * c.zoom], [])
  const toFont = useCallback((sx: number, sy: number, c: CanvasState = csRef.current): [number, number] =>
    [(sx - c.panX) / c.zoom, (c.panY - sy) / c.zoom], [])

  const snapPt = useCallback((x: number, y: number): [number, number] => {
    let X = Math.round(x), Y = Math.round(y)
    const f = fontRef.current
    if (snapRef.current && f) {
      const tol = 6 / csRef.current.zoom
      for (const gx of [0, advanceRef.current]) if (Math.abs(x - gx) < tol) X = gx
      for (const gy of [0, f.xHeight, f.capHeight, f.ascender, f.descender]) if (Math.abs(y - gy) < tol) Y = gy
    }
    return [X, Y]
  }, [])

  // Fit the em box in the canvas.
  const centerGlyph = useCallback((adv: number) => {
    const canvas = canvasRef.current
    const f = fontRef.current
    if (!canvas || !f) return
    const { width: cw, height: ch } = canvas.getBoundingClientRect()
    if (!cw || !ch) return
    const pad = 70
    const spanX = Math.max(adv + 200, f.unitsPerEm)
    const spanY = (f.ascender - f.descender) + 240
    const zoom = Math.min((cw - pad) / spanX, (ch - pad) / spanY)
    const panX = (cw - adv * zoom) / 2
    const panY = ch / 2 + ((f.ascender + f.descender) / 2) * zoom
    setCs({ zoom, panX, panY })
  }, [])

  const openGlyph = useCallback((code: number) => {
    setView(code)
    setOpenTabs(prev => (prev.includes(code) ? prev : [...prev, code]))
    setSel({ contours: [], points: [] })
    setPenPts(null)
    const f = fontRef.current
    const adv = f?.glyphs[String(code)]?.advance ?? (f ? defaultAdvance(f, code) : 600)
    setTimeout(() => centerGlyph(adv), 30)
  }, [centerGlyph])

  const closeTab = useCallback((code: number) => {
    setOpenTabs(prev => prev.filter(c => c !== code))
    setView(v => (v === code ? 'grid' : v))
  }, [])

  const zoomAt = useCallback((sx: number, sy: number, factor: number) => {
    setCs(prev => {
      const nz = Math.max(0.03, Math.min(12, prev.zoom * factor))
      const k = nz / prev.zoom
      return { zoom: nz, panX: sx - (sx - prev.panX) * k, panY: sy - (sy - prev.panY) * k }
    })
  }, [])

  // ── Selection helpers / edit operations ───────────────────────────────────────
  const selectedContourIdxs = useCallback((): number[] => {
    const s = selRef.current
    const set = new Set<number>(s.contours)
    for (const key of s.points) set.add(+key.split(':')[0])
    return [...set]
  }, [])

  const targetContourIdxs = useCallback((): number[] => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return []
    const selIdx = selectedContourIdxs()
    return selIdx.length ? selIdx : g.contours.map((_, i) => i)
  }, [cp, selectedContourIdxs])

  const flipSel = useCallback((axis: 'h' | 'v') => {
    if (cp == null) return
    const idxs = targetContourIdxs()
    if (!idxs.length) return
    commit(f => {
      const g = ensureGlyph(f, cp)
      const targets = idxs.map(i => g.contours[i]).filter(Boolean)
      const b = contoursBounds(targets)
      if (!b) return
      const mx = (p: [number, number]): [number, number] =>
        axis === 'h' ? [b.minX + b.maxX - p[0], p[1]] : [p[0], b.minY + b.maxY - p[1]]
      for (const c of targets) {
        for (const p of c) {
          const [x, y] = mx([p.x, p.y])
          p.x = Math.round(x); p.y = Math.round(y)
          if (p.hIn)  { const [hx, hy] = mx(p.hIn);  p.hIn  = [Math.round(hx), Math.round(hy)] }
          if (p.hOut) { const [hx, hy] = mx(p.hOut); p.hOut = [Math.round(hx), Math.round(hy)] }
        }
      }
    })
  }, [cp, commit, ensureGlyph, targetContourIdxs])

  const reverseSel = useCallback(() => {
    if (cp == null) return
    const idxs = targetContourIdxs()
    if (!idxs.length) return
    commit(f => {
      const g = ensureGlyph(f, cp)
      for (const i of idxs) if (g.contours[i]) g.contours[i] = reverseContour(g.contours[i])
    })
  }, [cp, commit, ensureGlyph, targetContourIdxs])

  const clearGlyph = useCallback(() => {
    if (cp == null) return
    setSel({ contours: [], points: [] })
    commit(f => { const g = f.glyphs[String(cp)]; if (g) g.contours = [] })
  }, [cp, commit])

  const copySel = useCallback(() => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return
    const idxs = targetContourIdxs()
    clipboardRef.current = JSON.parse(JSON.stringify(idxs.map(i => g.contours[i]).filter(Boolean))) as FontContour[]
  }, [cp, targetContourIdxs])

  const pasteSel = useCallback(() => {
    if (cp == null || !clipboardRef.current?.length) return
    const pasted = clipboardRef.current
    const prevLen = fontRef.current?.glyphs[String(cp)]?.contours.length ?? 0
    commit(f => {
      const g = ensureGlyph(f, cp)
      g.contours.push(...(JSON.parse(JSON.stringify(pasted)) as FontContour[]))
    })
    setSel({ contours: pasted.map((_, i) => prevLen + i), points: [] })
  }, [cp, commit, ensureGlyph])

  const cutSel = useCallback(() => {
    if (cp == null) return
    const g = fontRef.current?.glyphs[String(cp)]
    if (!g) return
    const idxs = targetContourIdxs()
    if (!idxs.length) return
    clipboardRef.current = JSON.parse(JSON.stringify(idxs.map(i => g.contours[i]).filter(Boolean))) as FontContour[]
    const dead = new Set(idxs)
    commit(f => {
      const gg = f.glyphs[String(cp)]
      if (gg) gg.contours = gg.contours.filter((_, i) => !dead.has(i))
    })
    setSel({ contours: [], points: [] })
  }, [cp, commit, targetContourIdxs])

  const duplicateSel = useCallback(() => {
    if (cp == null) return
    const f0 = fontRef.current
    const g = f0?.glyphs[String(cp)]
    if (!f0 || !g) return
    const idxs = targetContourIdxs()
    if (!idxs.length) return
    const off = Math.max(1, Math.round((f0.unitsPerEm || 1000) / 40))
    const shift = (h: [number, number]): [number, number] => [h[0] + off, h[1] - off]
    const copies: FontContour[] = idxs.map(i => g.contours[i]).filter(Boolean).map(c => c.map(p => ({
      x: p.x + off, y: p.y - off,
      ...(p.hIn  ? { hIn:  shift(p.hIn)  } : {}),
      ...(p.hOut ? { hOut: shift(p.hOut) } : {}),
    })))
    const prevLen = g.contours.length
    commit(f => { ensureGlyph(f, cp).contours.push(...(JSON.parse(JSON.stringify(copies)) as FontContour[])) })
    setSel({ contours: copies.map((_, i) => prevLen + i), points: [] })
  }, [cp, commit, ensureGlyph, targetContourIdxs])

  // ── Point-level ops (node tool: double-click and context menu) ────────────────
  const {
    closePen, togglePointSmooth, insertPointOnSegment, rotateSel, pathfinderSel, simplifySel,
    smoothSel, offsetSel, deleteSel, deletePointAt, selectAll, copyGlyphAt, pasteIntoGlyphAt,
    clearGlyphAt, nudgeSel,
  } = useGlyphOps({
    cp, commit, setSel, fontRef, clipboardRef, ensureGlyph, viewRef, selRef, selectedContourIdxs,
    penRef, setPenPts, setPenMouse,
  })

  // ── Hit testing ───────────────────────────────────────────────────────────────
  const {
    hitMetric, hitPoint, hitHandle, hitContour, hitSegment,
  } = useHitTesting({
    cp, fontRef, toScreen, selectedContourIdxs, canvasRef, toFont, csRef,
  })

  // ── Pointer handlers ──────────────────────────────────────────────────────────
  const applyFromSnapshot = useCallback((origJson: string, mut: (f: FontData) => void) => {
    const base = JSON.parse(origJson) as FontData
    mut(base)
    setFont(base)
  }, [])

  const onPointerDown = useCallback((e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current
    const f = fontRef.current
    if (!canvas || !f || cp == null) return
    canvas.setPointerCapture(e.pointerId)
    const rect = canvas.getBoundingClientRect()
    const sx = e.clientX - rect.left, sy = e.clientY - rect.top
    const [fx, fy] = toFont(sx, sy)
    const tl = toolRef.current

    if (e.button === 1 || tl === 'hand' || spaceRef.current) {
      dragRef.current = { type: 'pan', sx: e.clientX, sy: e.clientY, orig: { ...csRef.current } }
      return
    }
    if (tl === 'zoom') { zoomAt(sx, sy, e.altKey ? 1 / 1.25 : 1.25); return }

    if (tl === 'pencil') {
      pencilPtsRef.current = [[fx, fy]]
      setPencilPts(pencilPtsRef.current)
      dragRef.current = { type: 'pencil' }
      return
    }

    if (tl === 'pen') {
      const pts = penRef.current
      if (pts && pts.length >= 2) {
        const [f0x, f0y] = toScreen(pts[0].x, pts[0].y)
        if (Math.hypot(f0x - sx, f0y - sy) <= 8) { closePen(); return }
      }
      const [X, Y] = snapPt(fx, fy)
      const idx = pts?.length ?? 0
      setPenPts(prev => [...(prev ?? []), { x: X, y: Y }])
      dragRef.current = { type: 'pen-handle', index: idx, start: [X, Y] }
      return
    }

    if (tl === 'rect' || tl === 'ellipse') {
      const [X, Y] = snapPt(fx, fy)
      dragRef.current = { type: 'shape', x0: X, y0: Y }
      setShapeDraft({ x0: X, y0: Y, x1: X, y1: Y })
      return
    }

    // Advance-width line (select/node tools).
    const [advSx] = toScreen(advanceRef.current, 0)
    if (Math.abs(advSx - sx) <= 5) {
      dragRef.current = { type: 'advance', origJson: JSON.stringify(f) }
      return
    }

    // Vertical metric guides - only where they are not covered by the outline,
    // so clicking a contour that crosses a guide still selects the contour.
    const mkey = hitMetric(sy)
    if (mkey && !hitPoint(sx, sy) && !hitHandle(sx, sy) && hitContour(sx, sy) == null) {
      dragRef.current = { type: 'metric', key: mkey, origJson: JSON.stringify(f) }
      return
    }

    if (tl === 'node') {
      const h = hitHandle(sx, sy)
      if (h) {
        const p = f.glyphs[String(cp)]?.contours[h.ci]?.[h.pi]
        let mirrored = false
        if (p?.hIn && p?.hOut) {
          const dx1 = p.hOut[0] - p.x, dy1 = p.hOut[1] - p.y
          const dx2 = p.hIn[0] - p.x,  dy2 = p.hIn[1] - p.y
          mirrored = Math.abs(dx1 + dx2) < 2 && Math.abs(dy1 + dy2) < 2
        }
        dragRef.current = { type: 'handle', ...h, mirrored, origJson: JSON.stringify(f) }
        return
      }
      const p = hitPoint(sx, sy)
      if (p) {
        const key = `${p.ci}:${p.pi}`
        setSel(prev => {
          if (e.shiftKey) {
            const pts = prev.points.includes(key) ? prev.points.filter(k => k !== key) : [...prev.points, key]
            return { contours: [], points: pts }
          }
          return prev.points.includes(key) ? prev : { contours: [], points: [key] }
        })
        dragRef.current = { type: 'move-points', start: [fx, fy], origJson: JSON.stringify(f) }
        return
      }
    }

    const ci = hitContour(sx, sy)
    if (ci != null) {
      setSel(prev => {
        if (e.shiftKey) {
          const cts = prev.contours.includes(ci) ? prev.contours.filter(c => c !== ci) : [...prev.contours, ci]
          return { contours: cts, points: [] }
        }
        return prev.contours.includes(ci) ? { contours: prev.contours, points: [] } : { contours: [ci], points: [] }
      })
      dragRef.current = { type: 'move-contours', start: [fx, fy], origJson: JSON.stringify(f) }
      return
    }

    if (!e.shiftKey) setSel({ contours: [], points: [] })
    dragRef.current = { type: 'marquee', x0: fx, y0: fy }
    setMarquee({ x0: fx, y0: fy, x1: fx, y1: fy })
  }, [cp, toFont, toScreen, snapPt, zoomAt, closePen, hitHandle, hitPoint, hitContour, hitMetric])

  const onPointerMove = useCallback((e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current
    if (!canvas || cp == null) return
    const rect = canvas.getBoundingClientRect()
    const sx = e.clientX - rect.left, sy = e.clientY - rect.top
    const [fx, fy] = toFont(sx, sy)
    const d = dragRef.current

    if (!d) {
      if (toolRef.current === 'pen' && penRef.current?.length) setPenMouse([fx, fy])
      // Guide hover feedback (select/node tools only).
      const tl = toolRef.current
      if (tl === 'select' || tl === 'node') {
        const [advSx] = toScreen(advanceRef.current, 0)
        const over: MetricKey | 'advance' | null =
          Math.abs(advSx - sx) <= 5 ? 'advance'
          : (hitMetric(sy) && !hitPoint(sx, sy) && !hitHandle(sx, sy) && hitContour(sx, sy) == null ? hitMetric(sy) : null)
        setHotGuide(prev => (prev === over ? prev : over))
      } else setHotGuide(prev => (prev === null ? prev : null))
      return
    }

    switch (d.type) {
      case 'pan': {
        setCs({ ...d.orig, panX: d.orig.panX + (e.clientX - d.sx), panY: d.orig.panY + (e.clientY - d.sy) })
        break
      }
      case 'pen-handle': {
        const [X, Y] = snapPt(fx, fy)
        setPenPts(prev => {
          if (!prev) return prev
          const next = prev.slice()
          const p = { ...next[d.index] }
          if (Math.hypot(X - p.x, Y - p.y) > 2) {
            p.hOut = [X, Y]
            p.hIn = [2 * p.x - X, 2 * p.y - Y]
          } else {
            delete p.hOut; delete p.hIn
          }
          next[d.index] = p
          return next
        })
        break
      }
      case 'advance': {
        const [X] = snapPt(fx, fy)
        applyFromSnapshot(d.origJson, f => {
          const g = ensureGlyph(f, cp)
          g.advance = Math.max(0, Math.round(X))
        })
        setHotGuide('advance')
        break
      }
      case 'metric': {
        // No snapping here: the dragged guide is itself a snap target, which
        // would make it sticky. Round to the nearest font unit instead.
        applyFromSnapshot(d.origJson, f => {
          f[d.key] = clampMetric(f, d.key, Math.round(fy))
        })
        setHotGuide(d.key)
        break
      }
      case 'move-points': {
        const dx = Math.round(fx - d.start[0]), dy = Math.round(fy - d.start[1])
        const keys = selRef.current.points
        applyFromSnapshot(d.origJson, f => {
          const g = f.glyphs[String(cp)]
          if (!g) return
          for (const key of keys) {
            const [ci, pi] = key.split(':').map(Number)
            const p = g.contours[ci]?.[pi]
            if (!p) continue
            p.x += dx; p.y += dy
            if (p.hIn)  p.hIn  = [p.hIn[0] + dx,  p.hIn[1] + dy]
            if (p.hOut) p.hOut = [p.hOut[0] + dx, p.hOut[1] + dy]
          }
        })
        break
      }
      case 'move-contours': {
        const dx = Math.round(fx - d.start[0]), dy = Math.round(fy - d.start[1])
        const idxs = selRef.current.contours
        applyFromSnapshot(d.origJson, f => {
          const g = f.glyphs[String(cp)]
          if (!g) return
          for (const ci of idxs) {
            g.contours[ci]?.forEach(p => {
              p.x += dx; p.y += dy
              if (p.hIn)  p.hIn  = [p.hIn[0] + dx,  p.hIn[1] + dy]
              if (p.hOut) p.hOut = [p.hOut[0] + dx, p.hOut[1] + dy]
            })
          }
        })
        break
      }
      case 'handle': {
        const [X, Y] = snapPt(fx, fy)
        const mirror = d.mirrored && !e.altKey
        applyFromSnapshot(d.origJson, f => {
          const p = f.glyphs[String(cp)]?.contours[d.ci]?.[d.pi]
          if (!p) return
          p[d.side] = [X, Y]
          const other = d.side === 'hIn' ? 'hOut' : 'hIn'
          if (mirror && p[other]) p[other] = [2 * p.x - X, 2 * p.y - Y]
        })
        break
      }
      case 'shape': {
        const [X, Y] = snapPt(fx, fy)
        setShapeDraft({ x0: d.x0, y0: d.y0, x1: X, y1: Y })
        break
      }
      case 'marquee': {
        setMarquee({ x0: d.x0, y0: d.y0, x1: fx, y1: fy })
        break
      }
      case 'pencil': {
        if (pencilPtsRef.current) {
          pencilPtsRef.current = [...pencilPtsRef.current, [fx, fy]]
          setPencilPts(pencilPtsRef.current)
        }
        break
      }
    }
  }, [cp, toFont, toScreen, snapPt, applyFromSnapshot, ensureGlyph, hitMetric, hitPoint, hitHandle, hitContour])

  const onPointerUp = useCallback(() => {
    const d = dragRef.current
    dragRef.current = null
    if (!d || cp == null) { setMarquee(null); return }

    switch (d.type) {
      case 'pen-handle':
        break   // point already in penPts; nothing to finalize
      case 'advance':
      case 'metric':
      case 'move-points':
      case 'move-contours':
      case 'handle': {
        // Live edits already applied - record the pre-drag state for undo.
        if (fontRef.current && JSON.stringify(fontRef.current) !== d.origJson) pushHistory(d.origJson)
        break
      }
      case 'shape': {
        const draft = shapeDraft
        setShapeDraft(null)
        if (!draft) break
        const x0 = Math.min(draft.x0, draft.x1), x1 = Math.max(draft.x0, draft.x1)
        const y0 = Math.min(draft.y0, draft.y1), y1 = Math.max(draft.y0, draft.y1)
        if (x1 - x0 < 4 || y1 - y0 < 4) break
        let contour: FontContour
        if (toolRef.current === 'rect') {
          contour = [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }]
        } else {
          const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2
          const rx = (x1 - x0) / 2, ry = (y1 - y0) / 2
          const kx = rx * 0.5523, ky = ry * 0.5523
          const R = Math.round
          contour = [
            { x: R(cx + rx), y: R(cy), hIn: [R(cx + rx), R(cy - ky)], hOut: [R(cx + rx), R(cy + ky)] },
            { x: R(cx), y: R(cy + ry), hIn: [R(cx + kx), R(cy + ry)], hOut: [R(cx - kx), R(cy + ry)] },
            { x: R(cx - rx), y: R(cy), hIn: [R(cx - rx), R(cy + ky)], hOut: [R(cx - rx), R(cy - ky)] },
            { x: R(cx), y: R(cy - ry), hIn: [R(cx - kx), R(cy - ry)], hOut: [R(cx + kx), R(cy - ry)] },
          ]
        }
        {
          const prevLen = fontRef.current?.glyphs[String(cp)]?.contours.length ?? 0
          commit(f => { ensureGlyph(f, cp).contours.push(contour) })
          setSel({ contours: [prevLen], points: [] })
        }
        break
      }
      case 'marquee': {
        const m = marquee
        setMarquee(null)
        if (!m) break
        const x0 = Math.min(m.x0, m.x1), x1 = Math.max(m.x0, m.x1)
        const y0 = Math.min(m.y0, m.y1), y1 = Math.max(m.y0, m.y1)
        if (x1 - x0 < 3 && y1 - y0 < 3) break
        const g = fontRef.current?.glyphs[String(cp)]
        if (!g) break
        if (toolRef.current === 'node') {
          const pts: string[] = []
          g.contours.forEach((c, ci) => c.forEach((p, pi) => {
            if (p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1) pts.push(`${ci}:${pi}`)
          }))
          setSel({ contours: [], points: pts })
        } else {
          const cts: number[] = []
          g.contours.forEach((c, ci) => {
            const b = contoursBounds([c])
            if (b && b.minX >= x0 && b.maxX <= x1 && b.minY >= y0 && b.maxY <= y1) cts.push(ci)
          })
          setSel({ contours: cts, points: [] })
        }
        break
      }
      case 'pencil': {
        // Fit the freehand trace into a smooth closed contour: closed RDP then
        // Catmull-Rom-style auto handles (same primitives as Tracé > Simplifier/Lisser).
        const pts = pencilPtsRef.current
        pencilPtsRef.current = null
        setPencilPts(null)
        if (!pts || pts.length < 3) break
        const eps = Math.max(1, 3 / csRef.current.zoom)
        const raw: FontContour = pts.map(([x, y]) => ({ x: Math.round(x), y: Math.round(y) }))
        const contour = smoothContour(simplifyContour(raw, eps))
        if (contour.length < 3) break
        const prevLen = fontRef.current?.glyphs[String(cp)]?.contours.length ?? 0
        commit(f => { ensureGlyph(f, cp).contours.push(contour) })
        setSel({ contours: [prevLen], points: [] })
        break
      }
      case 'pan':
        break
    }
  }, [cp, commit, ensureGlyph, marquee, shapeDraft, pushHistory])

  const onDoubleClick = useCallback((e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current
    if (!canvas || cp == null || toolRef.current !== 'node') return
    const rect = canvas.getBoundingClientRect()
    const sx = e.clientX - rect.left, sy = e.clientY - rect.top
    // Toggle smooth (mirrored handles) ↔ corner (no handles), else insert a point.
    const p = hitPoint(sx, sy)
    if (p) { togglePointSmooth(p.ci, p.pi); return }
    const seg = hitSegment(sx, sy)
    if (seg) insertPointOnSegment(seg.ci, seg.pi, seg.t)
  }, [cp, hitPoint, hitSegment, togglePointSmooth, insertPointOnSegment])

  // ── Right-click context menus ─────────────────────────────────────────────────
  const {
    onGlyphCellContextMenu, onTabContextMenu, onCanvasContextMenu, ctxMenu,
  } = useFontContextMenus({
    t, cutSel, copySel, pasteSel, clipboardRef, duplicateSel, flipSel, rotateSel, reverseSel,
    pathfinderSel, simplifySel, smoothSel, offsetSel, deleteSel, canvasRef, fontRef, cp, hitMetric,
    toScreen, advanceRef, hitPoint, hitContour, commit, ensureGlyph, toolRef, selRef, setSel,
    togglePointSmooth, deletePointAt, hitSegment, insertPointOnSegment, undo, redo, selectAll,
    showFill, setShowFill, showGrid, setShowGrid, snapOn, setSnapOn, centerGlyph, clearGlyph,
    openGlyph, copyGlyphAt, pasteIntoGlyphAt, clearGlyphAt, closeTab, setOpenTabs, setView, zoomAt,
  })

  // ── Keyboard shortcuts ────────────────────────────────────────────────────────
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement)?.isContentEditable) return
      if (e.code === 'Space') { spaceRef.current = true }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault(); if (e.shiftKey) redo(); else undo(); return
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') { e.preventDefault(); redo(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); saveNow(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { e.preventDefault(); selectAll(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c') { copySel(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'x') { cutSel(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'v') { pasteSel(); return }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'd') { e.preventDefault(); duplicateSel(); return }
      if (typeof viewRef.current !== 'number') return
      switch (e.key) {
        case 'Escape':
          if (penRef.current) { setPenPts(null); setPenMouse(null) }
          else setSel({ contours: [], points: [] })
          break
        case 'Enter':
          if (penRef.current) closePen()
          break
        case 'Delete':
        case 'Backspace':
          deleteSel()
          break
        case 'ArrowLeft':  e.preventDefault(); nudgeSel(e.shiftKey ? -10 : -1, 0); break
        case 'ArrowRight': e.preventDefault(); nudgeSel(e.shiftKey ? 10 : 1, 0); break
        case 'ArrowUp':    e.preventDefault(); nudgeSel(0, e.shiftKey ? 10 : 1); break
        case 'ArrowDown':  e.preventDefault(); nudgeSel(0, e.shiftKey ? -10 : -1); break
        default: {
          if (e.ctrlKey || e.metaKey || e.altKey) break
          const k = e.key.toLowerCase()
          const map: Record<string, Tool> = { v: 'select', a: 'node', p: 'pen', n: 'pencil', r: 'rect', e: 'ellipse', h: 'hand', z: 'zoom' }
          if (map[k]) { setTool(map[k]); if (map[k] !== 'pen') { setPenPts(null); setPenMouse(null) } setPencilPts(null) }
        }
      }
    }
    const onKeyUp = (e: KeyboardEvent) => { if (e.code === 'Space') spaceRef.current = false }
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    return () => { window.removeEventListener('keydown', onKeyDown); window.removeEventListener('keyup', onKeyUp) }
  }, [undo, redo, saveNow, selectAll, copySel, cutSel, pasteSel, duplicateSel, deleteSel, nudgeSel, closePen])

  // ── Canvas rendering ──────────────────────────────────────────────────────────
  useCanvasRender({
    cp, font, canvasRef, toScreen, cs, showGrid, toFont, t, hotGuide, sel, showFill, tool, penPts,
    penMouse, pencilPts, shapeDraft, marquee,
  })

  // ── Derived metrics for the properties panel ──────────────────────────────────
  const glyphBounds = useMemo(() => (glyph ? contoursBounds(glyph.contours) : null), [glyph])
  const lsb = glyphBounds ? Math.round(glyphBounds.minX) : 0
  const rsb = glyphBounds ? Math.round(advance - glyphBounds.maxX) : advance

  // ── Export / Import (all common font formats) ─────────────────────────────────
  const doExport = useCallback((fmt: FontFileFormat) => {
    const f = fontRef.current
    if (!f) return
    import('./fontFormats')
      .then(({ exportFont }) => exportFont(f, fmt, project?.title || 'police'))
      .then(name => setExportNote(t('font_export_done', { name })))
      .catch((err: unknown) => setExportNote(t('font_export_error', { message: (err as Error)?.message ?? '?' })))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project?.title, t])

  const importInputRef = useRef<HTMLInputElement>(null)
  const [pendingImport, setPendingImport] = useState<FontData | null>(null)

  // Replaces the whole document with the imported font - undoable (Ctrl+Z).
  const applyImport = useCallback((imported: FontData) => {
    setFont(prev => {
      if (prev) pushHistory(JSON.stringify(prev))
      return imported
    })
    setView('grid')
    setOpenTabs([])
    setSel({ contours: [], points: [] })
    setPenPts(null)
  }, [pushHistory])

  const onImportFile = useCallback((f: File) => {
    import('./fontFormats')
      .then(async ({ bufferToFontData, formatOfFileName }) => {
        const format = formatOfFileName(f.name)
        if (!format) throw new Error(f.name)
        return bufferToFontData(await f.arrayBuffer(), format)
      })
      .then(data => {
        const cur = fontRef.current
        if (cur && countDrawnGlyphs(cur) > 0) setPendingImport(data)
        else applyImport(data)
      })
      .catch((err: unknown) => setExportNote(t('font_import_error', { message: (err as Error)?.message ?? '?' })))
  }, [applyImport, t])
  useEffect(() => {
    if (!exportNote) return
    const id = setTimeout(() => setExportNote(null), 6000)
    return () => clearTimeout(id)
  }, [exportNote])

  // ── Dock panels ───────────────────────────────────────────────────────────────
  if (!font) {
    return (
      <div className="h-full flex items-center justify-center" style={{ background: C.bg }}>
        <p className="text-sm" style={{ color: C.textDim }}>{t('common_loading')}</p>
      </div>
    )
  }

  const {
    fontPanels,
  } = buildFontPanels({
    t, font, view, openGlyph, onGlyphCellContextMenu, cp, glyph, advance, commit, ensureGlyph, lsb,
    rsb, flipSel, copySel, pasteSel, reverseSel, clearGlyph,
  })

  const toolHint = tool === 'pen' ? t('font_pen_hint')
    : tool === 'node' ? t('font_node_hint')
    : tool === 'select' ? `${t('font_select_hint')} · ${t('font_guides_hint')}`
    : t('font_select_hint')

  const cursor = tool === 'hand' ? 'grab'
    : tool === 'zoom' ? 'zoom-in'
    : tool === 'pen' || tool === 'pencil' || tool === 'rect' || tool === 'ellipse' ? 'crosshair'
    : hotGuide === 'advance' ? 'ew-resize'
    : hotGuide ? 'ns-resize'
    : 'default'

  return renderFontEditor({
    flushSave, navigate, titleDraft, setTitleDraft, commitTitle, t, font, starMut, project, trashMut,
    saveNow, importInputRef, doExport, undo, redo, cutSel, copySel, pasteSel, duplicateSel, selectAll,
    deleteSel, flipSel, cp, rotateSel, reverseSel, clearGlyph, pathfinderSel, simplifySel, smoothSel,
    offsetSel, canvasRef, zoomAt, centerGlyph, advance, showFill, setShowFill, showGrid, setShowGrid,
    snapOn, setSnapOn, exportNote, penPts, toolHint, setPenPts, setPenMouse, setPencilPts, setTool,
    tool, cs, setView, view, openTabs, onTabContextMenu, openGlyph, closeTab, fontPanels,
    onGlyphCellContextMenu, cursor, onPointerDown, onPointerMove, onPointerUp, onDoubleClick,
    setHotGuide, onCanvasContextMenu, ctxMenu, onImportFile, pendingImport, applyImport,
    setPendingImport,
  })
}
