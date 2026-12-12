import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useParams, useNavigate } from 'react-router-dom'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import * as pdfjsLib from 'pdfjs-dist'
import type { PDFDocumentProxy, PDFPageProxy } from 'pdfjs-dist'
import { ArrowUp, ArrowDown } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { uid } from '../shared/uid'
import { pdfWriterApi, type Annotation } from '../api'
import { extractPageElements } from './pdfExtract'
import { buildAnnotatedPdf, type ExportPage } from './pdfExport'
import { useAuthStore, pickImageFile } from '@kubuno/sdk'
import { useConfirm } from '@kubuno/sdk'
import { MenuDropdown } from '@ui'
import { useDebouncedAutosave } from '../shared/useAutosave'
import { recognizeImage, disposeOcr, type OcrLang } from './pdfOcr'
import { usePdfFonts } from './pdfFonts'
import { type PlacedSignature } from './PdfSignatureDialog'
import { Tool, clampScale, VIEW_PAD, AlignKind } from './editor/constants'
import { renderPdfWriter } from './editor/renderPdfWriter'
import { usePdfPanels } from './editor/usePdfPanels'
import { buildOverlayRenderers } from './editor/overlayRenderers'
import { buildAnnotationRenderers } from './editor/annotationRenderers'
import { useCanvasInteractions } from './editor/useCanvasInteractions'

pdfjsLib.GlobalWorkerOptions.workerSrc = new URL(
  'pdfjs-dist/build/pdf.worker.min.mjs',
  import.meta.url,
).href

// ── Local types ─────────────────────────────────────────────────────────────

// ── Composant principal ───────────────────────────────────────────────────────

export default function PdfWriterEditorPage() {
  const { t } = useTranslation('paintsharp')
  const { confirm, confirmState, handleConfirm, handleCancel } = useConfirm()
  const { id }    = useParams<{ id: string }>()
  const navigate  = useNavigate()
  const qc        = useQueryClient()
  const token     = useAuthStore(s => s.accessToken)

  // ── General state ──────────────────────────────────────────────────────────
  const [activeTool, setActiveTool] = useState<Tool>('select')
  const [currentPage, setCurrentPage]   = useState(1)
  const [scale, setScale]               = useState(1.0)
  const [pdfDoc, setPdfDoc]             = useState<PDFDocumentProxy | null>(null)
  const [loading, setLoading]           = useState(true)
  const [saving, setSaving]             = useState(false)
  const [dirty, setDirty]               = useState(false)

  // Annotations for the current page (editable in memory, saved on demand)
  const [annotations, setAnnotations]   = useState<Annotation[]>([])
  // Multi-selection (Acrobat-style: Shift-click + rubber band). The last
  // element added is the "primary" one (resize handles, properties panel).
  const [selectedIds, setSelectedIds]   = useState<string[]>([])
  const selectedId = selectedIds.length ? selectedIds[selectedIds.length - 1] : null
  const selectOnly = useCallback((id: string | null) => setSelectedIds(id ? [id] : []), [])
  const toggleSel  = useCallback((id: string) => setSelectedIds(prev => prev.includes(id) ? prev.filter(x => x !== id) : [...prev, id]), [])
  const clearSel   = useCallback(() => setSelectedIds([]), [])
  // In-place text editing (double-click) + element move/resize.
  const [editingTextId, setEditingTextId] = useState<string | null>(null)
  const [converting, setConverting]     = useState(false)
  // Element drag: move (possibly grouped), resize
  // or rotation (single element, dedicated handle).
  const elDragRef = useRef<{
    id: string; mode: 'move' | 'resize' | 'rotate'; handle?: string; startX: number; startY: number
    orig: { x: number; y: number; width: number; height: number }
    origRot?: number                                  // starting rotation (rotate mode)
    center?: { x: number; y: number }                 // rotation centre (PDF points)
    startAngle?: number                               // cursor→centre angle at mousedown
    group?: { id: string; x: number; y: number }[]   // original positions for a grouped move
    moved?: boolean                                   // actually moved (otherwise = plain click)
  } | null>(null)
  const dragSnappedRef = useRef(false) // history: snapshot once on the first move
  // Original positions of the selected elements (for a grouped move).
  const dragOrigRef = useRef<Map<string, { x: number; y: number; points?: [number, number][] }>>(new Map())
  // Context menu (right click) on an object - rendered through @ui MenuDropdown.
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; id: string } | null>(null)
  // Zoom level menu (Acrobat-style).
  const [zoomMenu, setZoomMenu] = useState<{ x: number; y: number } | null>(null)
  // OCR (text recognition) - options dialog + progress state.
  const [ocrDialog, setOcrDialog]   = useState(false)
  const [ocrLang, setOcrLang]       = useState<OcrLang>('fra+eng')
  const [ocrScope, setOcrScope]     = useState<'page' | 'doc'>('page')
  const [ocrMode, setOcrMode]       = useState<'editable' | 'invisible'>('editable')
  const [ocrRunning, setOcrRunning] = useState(false)
  const [ocrStatus, setOcrStatus]   = useState('')
  const [ocrPct, setOcrPct]         = useState(0)
  const [ocrResultMsg, setOcrResultMsg] = useState<string | null>(null)
  // Internal clipboard (cut / copy / paste of annotations).
  const clipboardRef = useRef<Annotation[]>([])
  const [clipCount, setClipCount] = useState(0)
  // History version → recompute canUndo/canRedo on render.
  const [histVer, setHistVer] = useState(0)
  // Signature waiting to be placed (click on the page).
  const pendingSigRef = useRef<PlacedSignature | null>(null)
  // Custom stamp (free text + colour).
  const [customStampText, setCustomStampText]   = useState('')
  const [customStampColor, setCustomStampColor] = useState('#d93025')
  // Offered fonts (built-in + System/Fonts) and default text font.
  const fonts = usePdfFonts()
  const fontsRef = useRef(fonts)
  fontsRef.current = fonts
  const [fontFamily, setFontFamily] = useState('Helvetica')
  // Printing in progress (export → hidden iframe → print).
  const [printing, setPrinting] = useState(false)

  // ── Canvas navigation (Acrobat-style pan / zoom) ────────────────────────
  const scrollRef = useRef<HTMLDivElement>(null)
  const [handTool, setHandTool]   = useState(false)   // Hand tool active
  const [spaceDown, setSpaceDown] = useState(false)   // space bar held → temporary pan
  const panRef = useRef<{ x: number; y: number; sl: number; st: number } | null>(null)
  const [panning, setPanning]     = useState(false)
  // Magnetic alignment guides (screen px) displayed while dragging.
  const [guides, setGuides] = useState<{ v: number[]; h: number[] }>({ v: [], h: [] })
  // Rubber-band selection rectangle (screen px, relative to the page container).
  const [marquee, setMarquee] = useState<{ x: number; y: number; w: number; h: number } | null>(null)
  const marqueeStartRef = useRef<{ x: number; y: number } | null>(null)
  const shiftRef = useRef(false)

  // Tool being drawn (freehand)
  const [drawing, setDrawing]           = useState(false)
  // Points of the ink in progress - kept in a ref (no re-render per point: fluid stroke).
  const freehandRef = useRef<[number, number][]>([])

  // Tool being drawn (shapes / markup)
  const [shapeDraft, setShapeDraft]     = useState<{ x: number; y: number; w: number; h: number } | null>(null)
  const [shapeStart, setShapeStart]     = useState<{ x: number; y: number } | null>(null)

  // Modal signature
  const [showSigPanel, setShowSigPanel]     = useState(false)
  const [showStampPicker, setShowStampPicker] = useState(false)
  const [activeStamp, setActiveStamp]       = useState<string>('approved')
  const [selectedColor, setSelectedColor]   = useState('#ffff00')
  const [fontSize, setFontSize]             = useState(14)

  // Refs
  const canvasRef     = useRef<HTMLCanvasElement>(null)
  const overlayRef    = useRef<SVGSVGElement>(null)
  const drawCanvasRef = useRef<HTMLCanvasElement>(null)
  const pageRef       = useRef<PDFPageProxy | null>(null)

  // Aligns the logical size (CSS px) of the SVG overlay + drawing layer with the
  // rendered page, oversampling the drawing canvas by DPR (crisp strokes).
  const syncOverlaySize = useCallback((w: number, h: number, dpr: number) => {
    const ov = overlayRef.current
    if (ov) {
      ov.setAttribute('width',  String(w))
      ov.setAttribute('height', String(h))
      ov.setAttribute('viewBox', `0 0 ${w} ${h}`)
    }
    const dc = drawCanvasRef.current
    if (dc) {
      dc.width  = Math.round(w * dpr)
      dc.height = Math.round(h * dpr)
      dc.style.width  = `${w}px`
      dc.style.height = `${h}px`
      dc.getContext('2d')?.setTransform(dpr, 0, 0, dpr, 0, 0)
    }
  }, [])

  // ── Server data ───────────────────────────────────────────────────────
  const { data: docData } = useQuery({
    queryKey: ['pdf-doc', id],
    queryFn:  () => pdfWriterApi.getDocument(id!).then(r => r.data),
    enabled:  !!id,
  })

  // ── Editable title (standard WorkspaceShell) - synced from the document ─
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (docData?.title != null) setTitleDraft(docData.title) }, [docData?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => pdfWriterApi.updateDocument(id!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['pdf-doc', id] }) },
  })
  const starMut = useMutation({
    mutationFn: (is_starred: boolean) => pdfWriterApi.updateDocument(id!, { is_starred }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['pdf-doc', id] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => pdfWriterApi.trashDocument(id!),
    onSuccess: () => { navigate('/paintsharp/pdfwriter') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== docData?.title) renameMut.mutate(v)
    else if (!v && docData?.title) setTitleDraft(docData.title)
  }

  const { data: pageData } = useQuery({
    queryKey: ['pdf-page', id, currentPage],
    queryFn:  () => pdfWriterApi.getPage(id!, currentPage).then(r => r.data),
    enabled:  !!id,
    staleTime: 0,
  })

  // Pages "converted to editable elements" (extracted content) → hide the original
  // rendering and only show the manipulable elements (text/images).
  // editMode = whole document editable → each page is extracted lazily.
  const docSettings = (docData as unknown as { settings?: { extractedPages?: number[]; editMode?: boolean } } | undefined)?.settings
  const editMode    = docSettings?.editMode === true
  const isExtracted = (docSettings?.extractedPages ?? []).includes(currentPage)
  const docSettingsRef = useRef(docSettings)
  docSettingsRef.current = docSettings
  const extractingRef = useRef<Set<number>>(new Set())

  const { data: sigsData } = useQuery({
    queryKey: ['pdf-signatures'],
    queryFn:  () => pdfWriterApi.listSignatures().then(r => r.data.signatures),
  })

  const saveMut = useMutation({
    mutationFn: () => pdfWriterApi.savePage(id!, currentPage, { annotations }),
    onSuccess:  () => { setDirty(false); setSaving(false) },
    onSettled:  () => setSaving(false),
  })

  // Reliable autosave (debounce + flush on unmount/close) in addition to
  // manual saving. (Saves the current page's annotations.)
  useDebouncedAutosave(annotations, !!id, () => saveMut.mutate())

  // ── Page management (Acrobat-style: add / delete / rotate) ───────
  const refreshDoc = () => { qc.invalidateQueries({ queryKey: ['pdf-doc', id] }); qc.invalidateQueries({ queryKey: ['pdf-page', id] }) }
  const addPageMut = useMutation({
    mutationFn: (after: number) => pdfWriterApi.addPage(id!, { width: pageW, height: pageH, after }),
    onSuccess: (r) => { refreshDoc(); if (r?.data?.page_number) setCurrentPage(r.data.page_number) },
  })
  const deletePageMut = useMutation({
    mutationFn: (n: number) => pdfWriterApi.deletePage(id!, n),
    onSuccess: () => { refreshDoc(); setCurrentPage(p => Math.max(1, p - 1)) },
  })
  const rotatePageMut = useMutation({
    mutationFn: ({ n, rot }: { n: number; rot: number }) => pdfWriterApi.rotatePage(id!, n, rot),
    onSuccess: () => refreshDoc(),
  })

  // Remaps annotations for a +90° clockwise page rotation: objects
  // stay "glued" to the content (like Acrobat). Point (x,y) of
  // the old displayed space (height oldH) → (oldH − y, x) in the new one.
  const remapAnnotations90 = (anns: Annotation[], oldH: number): Annotation[] =>
    anns.map(a => {
      const an = a as unknown as {
        type: string; x: number; y: number; width?: number; height?: number
        points?: [number, number][]; rotation?: number
      }
      if (an.points?.length) {
        const pts = an.points.map(p => [oldH - p[1], p[0]] as [number, number])
        return { ...a, points: pts, x: 0, y: 0 } as Annotation
      }
      if (an.type === 'line' || an.type === 'arrow') {
        // Exact vector via its two endpoints (no rotation field to handle).
        const p1 = { x: oldH - an.y, y: an.x }
        const p2 = { x: oldH - (an.y + (an.height ?? 0)), y: an.x + (an.width ?? 0) }
        return { ...a, x: p1.x, y: p1.y, width: p2.x - p1.x, height: p2.y - p1.y } as Annotation
      }
      const w = an.width ?? 20, h = an.height ?? 20
      const cx = an.x + w / 2, cy = an.y + h / 2
      const ncx = oldH - cy, ncy = cx
      const rot = ((an.rotation ?? 0) + 90) % 360
      return { ...a, x: ncx - w / 2, y: ncy - h / 2, rotation: rot === 0 ? undefined : rot } as Annotation
    })

  // Rotates a page by +90° by first remapping its annotations so that they
  // follow the content.
  const rotatePagePlus90 = useCallback(async (n: number) => {
    const meta = docData?.pages?.find(p => p.page_number === n)
    const rot = meta?.rotation ?? (n === currentPage ? (pageData?.rotation ?? 0) : 0)
    const bw = meta?.width ?? pageData?.width ?? 595
    const bh = meta?.height ?? pageData?.height ?? 842
    const oldH = rot % 180 !== 0 ? bw : bh   // DISPLAYED height before rotation
    try {
      if (n === currentPage) {
        const remapped = remapAnnotations90(annotationsRef.current, oldH)
        setAnnotations(remapped)
        await pdfWriterApi.savePage(id!, n, { annotations: remapped })
      } else {
        const r = await pdfWriterApi.getPage(id!, n)
        const remapped = remapAnnotations90((r.data.annotations as Annotation[]) ?? [], oldH)
        await pdfWriterApi.savePage(id!, n, { annotations: remapped })
      }
    } catch { /* best-effort remap: the rotation stays applied */ }
    rotatePageMut.mutate({ n, rot: (rot + 90) % 360 })
  }, [docData?.pages, currentPage, pageData?.rotation, pageData?.width, pageData?.height, id, rotatePageMut])

  // Sync annotations when the page changes (resets the undo/redo history)
  useEffect(() => {
    if (pageData) {
      setAnnotations((pageData.annotations as Annotation[]) ?? [])
      clearSel()
      historyRef.current = { past: [], future: [] }
      setHistVer(v => v + 1)
    }
  }, [pageData])

  // ── Chargement PDF ────────────────────────────────────────────────────────
  useEffect(() => {
    if (!id || !token) return
    let cancelled = false

    setLoading(true)
    const url = pdfWriterApi.sourceUrl(id)

    const loadPdf = async () => {
      try {
        const resp = await fetch(url, { headers: { Authorization: `Bearer ${token}` } })
        if (!resp.ok) { setLoading(false); return }
        const buf = await resp.arrayBuffer()
        if (cancelled) return
        // pdfjs v6: teardown goes through the loading task, no longer through the doc.
        const task = pdfjsLib.getDocument({ data: buf })
        const doc = await task.promise
        if (cancelled) { task.destroy(); return }
        setPdfDoc(doc)
      } finally {
        if (!cancelled) setLoading(false)
      }
    }

    loadPdf()
    return () => { cancelled = true }
  }, [id, token])

  // Page index in the source binary: follows reorderings. As long as
  // the server metadata has not answered, the original order is assumed.
  const srcIdx = pageData ? (pageData.source_index ?? null) : currentPage - 1
  const dbRot  = pageData?.rotation ?? 0
  const hasSourcePage = !!pdfDoc && srcIdx != null && srcIdx >= 0 && srcIdx < (pdfDoc?.numPages ?? 0)

  // Render the current page (unless the page is "extracted" → blank page + elements)
  useLayoutEffect(() => {
    if (!pdfDoc || !canvasRef.current || isExtracted || !hasSourcePage) return
    let cancelled = false

    pdfDoc.getPage((srcIdx as number) + 1).then(page => {
      if (cancelled) return
      pageRef.current = page
      // Logical viewport (CSS px) drives the overlay/coordinate space; the canvas
      // backing store is oversampled by the device pixel ratio so text stays crisp
      // at any zoom - like Acrobat's rendering. The DB rotation is applied on top
      // of the page's intrinsic /Rotate.
      const rot    = (((page.rotate + dbRot) % 360) + 360) % 360
      const dpr    = Math.min(window.devicePixelRatio || 1, 3)
      const vp     = rot === page.rotate ? page.getViewport({ scale }) : page.getViewport({ scale, rotation: rot })
      const vpHi   = rot === page.rotate ? page.getViewport({ scale: scale * dpr }) : page.getViewport({ scale: scale * dpr, rotation: rot })
      const canvas = canvasRef.current!
      canvas.width        = Math.round(vpHi.width)
      canvas.height       = Math.round(vpHi.height)
      canvas.style.width  = `${vp.width}px`
      canvas.style.height = `${vp.height}px`
      const ctx    = canvas.getContext('2d')!
      page.render({ canvas, canvasContext: ctx, viewport: vpHi })

      syncOverlaySize(vp.width, vp.height, dpr)
    })

    return () => { cancelled = true }
  }, [pdfDoc, currentPage, scale, isExtracted, srcIdx, dbRot, hasSourcePage])

  // Page dimensions (points) - from the server page, otherwise A4 by default.
  // A 90/270 rotation swaps the DISPLAYED width and height (annotation space).
  const basePageW = pageData?.width  ?? 595
  const basePageH = pageData?.height ?? 842
  const rotSwap = dbRot % 180 !== 0
  const pageW = rotSwap ? basePageH : basePageW
  const pageH = rotSwap ? basePageW : basePageH

  // ── Render a BLANK page when there is no source page ───────────────
  // (document created without import - or page added after import: the source API does
  //  not contain it; a real, sized blank page is drawn instead.)
  useLayoutEffect(() => {
    if ((pdfDoc && !isExtracted && hasSourcePage) || loading || !canvasRef.current) return
    const dpr = Math.min(window.devicePixelRatio || 1, 3)
    const w = Math.max(1, Math.round(pageW * scale))
    const h = Math.max(1, Math.round(pageH * scale))
    const canvas = canvasRef.current
    canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr)
    canvas.style.width = `${w}px`; canvas.style.height = `${h}px`
    const ctx = canvas.getContext('2d')!
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.fillStyle = '#ffffff'
    ctx.fillRect(0, 0, w, h)
    syncOverlaySize(w, h, dpr)
  }, [pdfDoc, loading, scale, pageW, pageH, currentPage, isExtracted, hasSourcePage])

  // ── Initial zoom computation ────────────────────────────────────────────────
  useEffect(() => {
    if (!pdfDoc) return
    pdfDoc.getPage(1).then(page => {
      const vp = page.getViewport({ scale: 1 })
      const fit = Math.min((window.innerWidth - 480) / vp.width, (window.innerHeight - 112) / vp.height, 1.5)
      setScale(Math.max(0.5, fit))
    })
  }, [pdfDoc])

  // Initial zoom for a blank page (no PDF).
  useEffect(() => {
    if (pdfDoc || !pageData) return
    const fit = Math.min((window.innerWidth - 480) / pageW, (window.innerHeight - 112) / pageH, 1.5)
    setScale(Math.max(0.5, fit))
  }, [pdfDoc, pageData, pageW, pageH])

  // ── Sauvegarde auto Ctrl+S ────────────────────────────────────────────────
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 's') {
        e.preventDefault()
        handleSave()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  // ── Helpers ───────────────────────────────────────────────────────────────

  // ── Undo / Redo (annotation history of the current page) ──────
  const annotationsRef = useRef(annotations)
  annotationsRef.current = annotations
  const scaleRef = useRef(scale)
  scaleRef.current = scale
  const historyRef = useRef<{ past: Annotation[][]; future: Annotation[][] }>({ past: [], future: [] })
  const clone = (a: Annotation[]) => JSON.parse(JSON.stringify(a)) as Annotation[]
  // Call BEFORE a discrete change (add, delete, drag start, edit…).
  const snapshot = useCallback(() => {
    const h = historyRef.current
    h.past.push(clone(annotationsRef.current))
    if (h.past.length > 60) h.past.shift()
    h.future = []
    setHistVer(v => v + 1)
  }, [])
  const undo = useCallback(() => {
    const h = historyRef.current
    if (!h.past.length) return
    h.future.push(clone(annotationsRef.current))
    setAnnotations(h.past.pop()!); clearSel(); setDirty(true)
    setHistVer(v => v + 1)
  }, [])
  const redo = useCallback(() => {
    const h = historyRef.current
    if (!h.future.length) return
    h.past.push(clone(annotationsRef.current))
    setAnnotations(h.future.pop()!); clearSel(); setDirty(true)
    setHistVer(v => v + 1)
  }, [])
  void histVer // (read implicitly: triggers the canUndo/canRedo re-render)
  const canUndo = historyRef.current.past.length > 0
  const canRedo = historyRef.current.future.length > 0

  const addAnnotation = useCallback((ann: Annotation) => {
    snapshot()
    setAnnotations(prev => [...prev, ann])
    setDirty(true)
    selectOnly(ann.id)
  }, [snapshot])

  const deleteSelected = useCallback(() => {
    const ids = selectedIds
    if (!ids.length) return
    snapshot()
    const set = new Set(ids)
    setAnnotations(prev => prev.filter(a => !set.has(a.id)))
    clearSel()
    setDirty(true)
  }, [selectedIds, snapshot, clearSel])

  // Updates an element (move / resize / content edit).
  const updateAnn = useCallback((aid: string, patch: Record<string, unknown>) => {
    setAnnotations(prev => prev.map(a => a.id === aid ? { ...a, ...patch } as Annotation : a))
    setDirty(true)
  }, [])

  // Bounding box of an annotation in PDF points (handles freehand + point elements).
  const bboxOf = useCallback((a: Annotation): { x: number; y: number; w: number; h: number } => {
    const an = a as unknown as { x: number; y: number; width?: number; height?: number; points?: [number, number][]; type: string }
    if (an.type === 'freehand' && an.points?.length) {
      const xs = an.points.map(p => p[0]), ys = an.points.map(p => p[1])
      const x0 = Math.min(...xs), y0 = Math.min(...ys)
      return { x: x0, y: y0, w: Math.max(...xs) - x0, h: Math.max(...ys) - y0 }
    }
    if (an.type === 'sticky-note') return { x: an.x, y: an.y, w: 20, h: 20 }
    const w = an.width ?? 0, h = an.height ?? 0
    return { x: Math.min(an.x, an.x + w), y: Math.min(an.y, an.y + h), w: Math.abs(w), h: Math.abs(h) }
  }, [])

  // Moves the selected element with the keyboard (arrows). Fine step = 1 pt, Shift = 10 pt.
  const nudgeSelected = useCallback((dx: number, dy: number) => {
    const ids = selectedIds
    if (!ids.length) return
    snapshot()
    const set = new Set(ids)
    setAnnotations(prev => prev.map(a => {
      if (!set.has(a.id)) return a
      const an = a as unknown as { x: number; y: number; points?: [number, number][] }
      if (an.points) return { ...a, points: an.points.map(p => [p[0] + dx, p[1] + dy] as [number, number]) } as Annotation
      return { ...a, x: an.x + dx, y: an.y + dy } as Annotation
    }))
    setDirty(true)
  }, [selectedIds, snapshot])

  // Duplicate an element (offset) + stacking order (z) via array order.
  const duplicateAnn = useCallback((aid: string) => {
    const src = annotationsRef.current.find(a => a.id === aid)
    if (!src) return
    snapshot()
    const copy = { ...clone([src])[0], id: uid() } as Annotation & { x: number; y: number }
    copy.x += 12; copy.y += 12
    setAnnotations(prev => [...prev, copy]); selectOnly(copy.id); setDirty(true)
  }, [snapshot])
  const reorderAnn = useCallback((aid: string, mode: 'front' | 'back' | 'forward' | 'backward') => {
    snapshot()
    setAnnotations(prev => {
      const i = prev.findIndex(a => a.id === aid)
      if (i < 0) return prev
      const arr = [...prev]; const [el] = arr.splice(i, 1)
      if (mode === 'front') arr.push(el)
      else if (mode === 'back') arr.unshift(el)
      else if (mode === 'forward') arr.splice(Math.min(arr.length, i + 1), 0, el)
      else arr.splice(Math.max(0, i - 1), 0, el)
      return arr
    })
    setDirty(true)
  }, [snapshot])

  // ── Presse-papiers interne (couper / copier / coller) ───────────────────────
  const copySelection = useCallback(() => {
    const set = new Set(selectedIds)
    const items = annotationsRef.current.filter(a => set.has(a.id))
    if (!items.length) return
    clipboardRef.current = clone(items)
    setClipCount(items.length)
  }, [selectedIds])
  const cutSelection = useCallback(() => {
    if (!selectedIds.length) return
    copySelection()
    deleteSelected()
  }, [selectedIds, copySelection, deleteSelected])
  const pasteClipboard = useCallback(() => {
    const items = clipboardRef.current
    if (!items.length) return
    snapshot()
    const copies = clone(items).map(a => {
      const c = { ...a, id: uid(), page: currentPage } as Annotation & { x: number; y: number; points?: [number, number][] }
      if (c.points) c.points = c.points.map(p => [p[0] + 16, p[1] + 16] as [number, number])
      c.x += 16; c.y += 16
      return c as Annotation
    })
    setAnnotations(prev => [...prev, ...copies])
    setSelectedIds(copies.map(c => c.id))
    setDirty(true)
  }, [snapshot, currentPage])

  // ── Alignment / distribution of the multi-selection ─────────────────────

  const moveAnnBy = (a: Annotation, dx: number, dy: number): Annotation => {
    const an = a as unknown as { points?: [number, number][]; x: number; y: number }
    if (an.points) return { ...a, points: an.points.map(p => [p[0] + dx, p[1] + dy] as [number, number]), x: an.x + dx, y: an.y + dy } as Annotation
    return { ...a, x: an.x + dx, y: an.y + dy } as Annotation
  }
  const alignSelected = useCallback((kind: AlignKind) => {
    const set = new Set(selectedIds)
    const sel = annotationsRef.current.filter(a => set.has(a.id))
    if (sel.length < 2) return
    snapshot()
    const boxes = new Map(sel.map(a => [a.id, bboxOf(a)]))
    const xs = sel.map(a => boxes.get(a.id)!)
    const left   = Math.min(...xs.map(b => b.x)),        right  = Math.max(...xs.map(b => b.x + b.w))
    const top    = Math.min(...xs.map(b => b.y)),        bottom = Math.max(...xs.map(b => b.y + b.h))
    const midX   = (left + right) / 2,                   midY   = (top + bottom) / 2
    setAnnotations(prev => prev.map(a => {
      if (!set.has(a.id)) return a
      const b = boxes.get(a.id)!
      let dx = 0, dy = 0
      if (kind === 'left') dx = left - b.x
      else if (kind === 'right') dx = right - (b.x + b.w)
      else if (kind === 'center-h') dx = midX - (b.x + b.w / 2)
      else if (kind === 'top') dy = top - b.y
      else if (kind === 'bottom') dy = bottom - (b.y + b.h)
      else if (kind === 'center-v') dy = midY - (b.y + b.h / 2)
      return moveAnnBy(a, dx, dy)
    }))
    setDirty(true)
  }, [selectedIds, snapshot, bboxOf])
  const distributeSelected = useCallback((axis: 'h' | 'v') => {
    const set = new Set(selectedIds)
    const sel = annotationsRef.current.filter(a => set.has(a.id))
    if (sel.length < 3) return
    snapshot()
    const entries = sel.map(a => ({ a, b: bboxOf(a) }))
    entries.sort((p, q) => axis === 'h' ? (p.b.x + p.b.w / 2) - (q.b.x + q.b.w / 2) : (p.b.y + p.b.h / 2) - (q.b.y + q.b.h / 2))
    const first = entries[0], last = entries[entries.length - 1]
    const c0 = axis === 'h' ? first.b.x + first.b.w / 2 : first.b.y + first.b.h / 2
    const c1 = axis === 'h' ? last.b.x + last.b.w / 2 : last.b.y + last.b.h / 2
    const step = (c1 - c0) / (entries.length - 1)
    const targets = new Map(entries.map((e, i) => [e.a.id, c0 + step * i]))
    setAnnotations(prev => prev.map(a => {
      if (!targets.has(a.id)) return a
      const b = bboxOf(a)
      const cur = axis === 'h' ? b.x + b.w / 2 : b.y + b.h / 2
      const d = targets.get(a.id)! - cur
      return moveAnnBy(a, axis === 'h' ? d : 0, axis === 'h' ? 0 : d)
    }))
    setDirty(true)
  }, [selectedIds, snapshot, bboxOf])

  // ── Rotation : helpers ──────────────────────────────────────────────────────
  const rotationOf = (a: Annotation): number => ((a as { rotation?: number }).rotation ?? 0)
  // Brings a point (PDF points) back into an element's UNROTATED frame, so
  // that the bounding-box hit test stays valid on a rotated object.
  const unrotatePoint = (a: Annotation, pt: { x: number; y: number }): { x: number; y: number } => {
    const rot = rotationOf(a)
    if (!rot) return pt
    const b = bboxOf(a)
    const cx = b.x + b.w / 2, cy = b.y + b.h / 2
    const rad = (-rot * Math.PI) / 180
    const dx = pt.x - cx, dy = pt.y - cy
    return { x: cx + dx * Math.cos(rad) - dy * Math.sin(rad), y: cy + dx * Math.sin(rad) + dy * Math.cos(rad) }
  }
  const hitTestR = (a: Annotation, pt: { x: number; y: number }): boolean => hitTest(a, unrotatePoint(a, pt))

  // Tests whether a point (in PDF points) lies on an element (bounding box).
  const hitTest = (a: Annotation, pt: { x: number; y: number }): boolean => {
    const an = a as unknown as { x: number; y: number; width?: number; height?: number; points?: [number, number][]; type: string }
    if (an.type === 'sticky-note') return pt.x >= an.x && pt.x <= an.x + 20 && pt.y >= an.y && pt.y <= an.y + 20
    if (an.type === 'freehand' && an.points?.length) {
      const xs = an.points.map(p => p[0]), ys = an.points.map(p => p[1])
      return pt.x >= Math.min(...xs) - 4 && pt.x <= Math.max(...xs) + 4 && pt.y >= Math.min(...ys) - 4 && pt.y <= Math.max(...ys) + 4
    }
    const w = an.width ?? 0, h = an.height ?? 0
    const x0 = Math.min(an.x, an.x + w), x1 = Math.max(an.x, an.x + w)
    const y0 = Math.min(an.y, an.y + h), y1 = Math.max(an.y, an.y + h)
    return pt.x >= x0 - 2 && pt.x <= x1 + 2 && pt.y >= y0 - 2 && pt.y <= y1 + 2
  }

  const startResize = (e: React.MouseEvent, a: Annotation, handle: string) => {
    e.stopPropagation()
    const an = a as unknown as { x: number; y: number; width?: number; height?: number }
    const { x, y } = coordsFromEvent(e)
    elDragRef.current = { id: a.id, mode: 'resize', handle, startX: x, startY: y, orig: { x: an.x, y: an.y, width: an.width ?? 0, height: an.height ?? 0 } }
  }

  const handleSave = useCallback(() => {
    setSaving(true)
    saveMut.mutate()
  }, [saveMut])

  const coordsFromEvent = (e: React.MouseEvent): { x: number; y: number } => {
    const rect = canvasRef.current!.getBoundingClientRect()
    return { x: e.clientX - rect.left, y: e.clientY - rect.top }
  }

  // Enables EDIT MODE for the whole document: extracts the current page right
  // away and flags the document → the other pages are extracted lazily on
  // l'ouverture (cf. effet plus bas).
  const enableEditMode = useCallback(async () => {
    const page = pageRef.current
    if (!page || converting) return
    setConverting(true)
    try {
      const els = await extractPageElements(page, currentPage, fontsRef.current)
      setAnnotations(els)
      clearSel()
      await pdfWriterApi.savePage(id!, currentPage, { annotations: els })
      const cur = (docSettingsRef.current ?? {}) as Record<string, unknown>
      const set = new Set<number>(((cur.extractedPages as number[]) ?? []))
      set.add(currentPage)
      await pdfWriterApi.updateDocument(id!, { settings: { ...cur, extractedPages: [...set], editMode: true } })
      qc.invalidateQueries({ queryKey: ['pdf-doc', id] })
      setDirty(false)
    } finally { setConverting(false) }
  }, [converting, currentPage, id, qc])

  // Lazy extraction: in edit mode, as soon as a not-yet-extracted page is
  // opened, its content (text + image layer) is extracted and persisted.
  useEffect(() => {
    if (!editMode || !pdfDoc || isExtracted) return
    const pnum = currentPage
    if (extractingRef.current.has(pnum)) return
    extractingRef.current.add(pnum)
    let cancelled = false
    setConverting(true)
    ;(async () => {
      const page = await pdfDoc.getPage(pnum)
      if (cancelled) return
      const els = await extractPageElements(page, pnum, fontsRef.current)
      if (cancelled) return
      setAnnotations(els); clearSel()
      await pdfWriterApi.savePage(id!, pnum, { annotations: els })
      const cur = (docSettingsRef.current ?? {}) as Record<string, unknown>
      const set = new Set<number>(((cur.extractedPages as number[]) ?? [])); set.add(pnum)
      await pdfWriterApi.updateDocument(id!, { settings: { ...cur, extractedPages: [...set], editMode: true } })
      qc.invalidateQueries({ queryKey: ['pdf-doc', id] })
    })().catch(() => {}).finally(() => { extractingRef.current.delete(pnum); if (!cancelled) setConverting(false) })
    return () => { cancelled = true }
  }, [editMode, pdfDoc, currentPage, isExtracted, id, qc])

  // Adds an image as a movable/resizable annotation element.
  const addImageFile = (file: File) => {
    const reader = new FileReader()
    reader.onload = () => {
      const src = reader.result as string
      const probe = new Image()
      probe.onload = () => {
        const ratio = probe.height / probe.width || 1
        const w = Math.min(pageW * 0.5, probe.width || 200)
        const h = w * ratio
        addAnnotation({
          id: uid(), type: 'image', page: currentPage,
          x: pageW / 2 - w / 2, y: pageH / 2 - h / 2, width: w, height: h,
          src, opacity: 1, createdAt: new Date().toISOString(),
        } as Annotation)
        setActiveTool('select')
      }
      probe.src = src
    }
    reader.readAsDataURL(file)
  }

  /** "Add an image": the image comes from the core picker. */
  const addImageFromPicker = async () => {
    const file = await pickImageFile({ title: t('pdf_add_image', { defaultValue: 'Add an image' }) })
    if (file) addImageFile(file)
  }

  // ── Zoom / fit (Acrobat-style) ──────────────────────────────────────
  // Sets the scale while keeping the screen point (cx,cy) stable under the cursor.
  const zoomTo = useCallback((next: number, cx?: number, cy?: number) => {
    const sc = scrollRef.current
    const prev = scaleRef.current
    const ns = clampScale(+next.toFixed(3))
    if (ns === prev) return
    if (sc && cx != null && cy != null) {
      const rect = sc.getBoundingClientRect()
      const ox = cx - rect.left, oy = cy - rect.top
      const ratio = ns / prev
      const targetL = ratio * (sc.scrollLeft + ox) - ox
      const targetT = ratio * (sc.scrollTop + oy) - oy
      // The canvas resizes at React commit; the scroll is applied afterwards.
      requestAnimationFrame(() => requestAnimationFrame(() => {
        const s2 = scrollRef.current; if (!s2) return
        s2.scrollLeft = targetL; s2.scrollTop = targetT
      }))
    }
    setScale(ns)
  }, [])
  const zoomBy = useCallback((factor: number) => {
    const sc = scrollRef.current
    if (sc) { const r = sc.getBoundingClientRect(); zoomTo(scaleRef.current * factor, r.left + sc.clientWidth / 2, r.top + sc.clientHeight / 2) }
    else zoomTo(scaleRef.current * factor)
  }, [zoomTo])
  const fitToWidth = useCallback(() => {
    const sc = scrollRef.current; if (!sc) return
    setScale(clampScale((sc.clientWidth - VIEW_PAD) / pageW))
  }, [pageW])
  const fitToPage = useCallback(() => {
    const sc = scrollRef.current; if (!sc) return
    setScale(clampScale(Math.min((sc.clientWidth - VIEW_PAD) / pageW, (sc.clientHeight - VIEW_PAD) / pageH)))
  }, [pageW, pageH])

  // Wheel zoom (Ctrl/⌘ held), centred on the cursor. Native, non-passive
  // listener (React makes onWheel passive → preventDefault ineffective).
  useEffect(() => {
    const sc = scrollRef.current; if (!sc) return
    const onWheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return
      e.preventDefault()
      const factor = Math.exp(-e.deltaY * 0.0015)
      zoomTo(scaleRef.current * factor, e.clientX, e.clientY)
    }
    sc.addEventListener('wheel', onWheel, { passive: false })
    return () => sc.removeEventListener('wheel', onWheel)
  }, [zoomTo])

  // ── Pan (Hand tool / space bar / middle click) ──────────────────────
  const startPan = useCallback((clientX: number, clientY: number) => {
    const sc = scrollRef.current; if (!sc) return
    panRef.current = { x: clientX, y: clientY, sl: sc.scrollLeft, st: sc.scrollTop }
    setPanning(true)
  }, [])
  useEffect(() => {
    if (!panning) return
    const onMove = (e: MouseEvent) => {
      const p = panRef.current, sc = scrollRef.current
      if (!p || !sc) return
      sc.scrollLeft = p.sl - (e.clientX - p.x)
      sc.scrollTop  = p.st - (e.clientY - p.y)
    }
    const onUp = () => { panRef.current = null; setPanning(false) }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
    return () => { window.removeEventListener('mousemove', onMove); window.removeEventListener('mouseup', onUp) }
  }, [panning])

  // Space bar held → temporary pan (released → back to the tool).
  useEffect(() => {
    const tagEditable = () => { const t = (document.activeElement?.tagName || '').toLowerCase(); return t === 'input' || t === 'textarea' }
    const down = (e: KeyboardEvent) => { if (e.code === 'Space' && !tagEditable()) { e.preventDefault(); setSpaceDown(true) } }
    const up   = (e: KeyboardEvent) => { if (e.code === 'Space') setSpaceDown(false) }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    return () => { window.removeEventListener('keydown', down); window.removeEventListener('keyup', up) }
  }, [])

  const totalPages = docData?.page_count ?? pdfDoc?.numPages ?? 1

  // Keyboard shortcuts: undo/redo, delete, arrow-key move,
  // zoom (Ctrl ±/0), select all, escape.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (document.activeElement?.tagName || '').toLowerCase()
      if (tag === 'input' || tag === 'textarea') return
      const k = e.key.toLowerCase()
      const mod = e.ctrlKey || e.metaKey
      if (mod && k === 'z') { e.preventDefault(); if (e.shiftKey) redo(); else undo() }
      else if (mod && k === 'y') { e.preventDefault(); redo() }
      else if (mod && k === 'a') { e.preventDefault(); setSelectedIds(annotationsRef.current.map(a => a.id)) }
      else if (mod && k === 'c') { e.preventDefault(); copySelection() }
      else if (mod && k === 'x') { e.preventDefault(); cutSelection() }
      else if (mod && k === 'v') { e.preventDefault(); pasteClipboard() }
      else if (mod && k === 'd') { e.preventDefault(); if (selectedIds.length === 1) duplicateAnn(selectedIds[0]) }
      else if (mod && (k === '+' || k === '=')) { e.preventDefault(); zoomBy(1.15) }
      else if (mod && k === '-') { e.preventDefault(); zoomBy(1 / 1.15) }
      else if (mod && k === '0') { e.preventDefault(); fitToPage() }
      else if (e.key === 'PageUp')   { e.preventDefault(); setCurrentPage(n => Math.max(1, n - 1)) }
      else if (e.key === 'PageDown') { e.preventDefault(); setCurrentPage(n => Math.min(totalPages, n + 1)) }
      else if (e.key === 'Escape') { setEditingTextId(null); setMarquee(null); marqueeStartRef.current = null; pendingSigRef.current = null; clearSel() }
      else if ((e.key === 'Delete' || e.key === 'Backspace') && selectedIds.length) { e.preventDefault(); deleteSelected() }
      else if (e.key === 'ArrowUp')    { e.preventDefault(); nudgeSelected(0, e.shiftKey ? -10 : -1) }
      else if (e.key === 'ArrowDown')  { e.preventDefault(); nudgeSelected(0, e.shiftKey ?  10 :  1) }
      else if (e.key === 'ArrowLeft')  { e.preventDefault(); nudgeSelected(e.shiftKey ? -10 : -1, 0) }
      else if (e.key === 'ArrowRight') { e.preventDefault(); nudgeSelected(e.shiftKey ?  10 :  1, 0) }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [undo, redo, deleteSelected, selectedIds, nudgeSelected, zoomBy, fitToPage, clearSel, copySelection, cutSelection, pasteClipboard, duplicateAnn, totalPages])

  const pxToPoint = (px: number) => px / scale  // canvas px → PDF points

  // ── Export: flatten all annotations into a real PDF ────────────────
  const [exporting, setExporting] = useState(false)
  // Builds the final PDF (reordered/rotated source + flattened annotations).
  const buildExportBlob = useCallback(async (): Promise<Blob> => {
    // Persist the current page first so its in-memory annotations are included.
    await pdfWriterApi.savePage(id!, currentPage, { annotations: annotationsRef.current })

    // Gather every page's size + annotations (annotations live per-page server-side).
    const pageList: ExportPage[] = (docData?.pages ?? []).map(p => ({
      page_number: p.page_number, width: p.width, height: p.height, rotation: p.rotation,
      sourceIndex: p.source_index,
    }))
    if (pageList.length === 0) pageList.push({ page_number: 1, width: pageW, height: pageH, rotation: dbRot, sourceIndex: srcIdx })

    const annotationsByPage = new Map<number, Annotation[]>()
    await Promise.all(pageList.map(async p => {
      if (p.page_number === currentPage) { annotationsByPage.set(p.page_number, annotationsRef.current); return }
      try {
        const r = await pdfWriterApi.getPage(id!, p.page_number)
        annotationsByPage.set(p.page_number, (r.data.annotations as Annotation[]) ?? [])
      } catch { annotationsByPage.set(p.page_number, []) }
    }))

    // Fetch the source PDF bytes (404 = blank document → pdf-lib builds fresh pages).
    let sourceBytes: ArrayBuffer | null = null
    try {
      const resp = await fetch(pdfWriterApi.sourceUrl(id!), { headers: { Authorization: `Bearer ${token}` } })
      if (resp.ok) sourceBytes = await resp.arrayBuffer()
    } catch { /* no source → blank */ }

    const bytes = await buildAnnotatedPdf({ sourceBytes, pages: pageList, annotationsByPage })
    return new Blob([bytes as BlobPart], { type: 'application/pdf' })
  }, [id, currentPage, docData?.pages, pageW, pageH, token, dbRot, srcIdx])

  const handleExport = useCallback(async () => {
    if (!id || exporting) return
    setExporting(true)
    try {
      const blob = await buildExportBlob()
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `${(docData?.title || 'document').replace(/[/\\?%*:|"<>]/g, '-')}.pdf`
      document.body.appendChild(a); a.click(); a.remove()
      setTimeout(() => URL.revokeObjectURL(url), 4000)
    } finally {
      setExporting(false)
    }
  }, [id, exporting, buildExportBlob, docData?.title])

  // ── Printing: flattened PDF → hidden iframe → browser dialog ─
  const printFrameRef = useRef<HTMLIFrameElement | null>(null)
  const handlePrint = useCallback(async () => {
    if (!id || printing) return
    setPrinting(true)
    try {
      const blob = await buildExportBlob()
      const url = URL.createObjectURL(blob)
      printFrameRef.current?.remove()
      const frame = document.createElement('iframe')
      frame.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;'
      frame.src = url
      frame.onload = () => {
        try { frame.contentWindow?.focus(); frame.contentWindow?.print() } catch { /* blocked */ }
        setTimeout(() => URL.revokeObjectURL(url), 60_000)
      }
      document.body.appendChild(frame)
      printFrameRef.current = frame
    } finally {
      setPrinting(false)
    }
  }, [id, printing, buildExportBlob])
  useEffect(() => () => { printFrameRef.current?.remove() }, [])

  // ── OCR: text recognition (Acrobat "Recognize Text"-style) ───
  // Renders the source page as a high-resolution image, runs the WASM OCR in
  // the browser, then inserts each recognised word as EDITABLE text (white background
  // hiding the scanned glyph underneath) → the document becomes editable/searchable.
  const ocrStatusLabel = useCallback((s: string): string => {
    if (s.includes('core')) return t('pdf_ocr_loading_core', { defaultValue: 'Chargement du moteur…' })
    if (s.includes('language') || s.includes('traineddata')) return t('pdf_ocr_loading_lang', { defaultValue: 'Chargement de la langue…' })
    if (s.includes('initializ')) return t('pdf_ocr_init', { defaultValue: 'Initialisation…' })
    if (s.includes('recogniz')) return t('pdf_ocr_recognizing', { defaultValue: 'Reconnaissance du texte…' })
    return t('pdf_ocr_working', { defaultValue: 'Traitement…' })
  }, [t])

  // Runs the OCR: scope current page or whole document; "editable text"
  // mode (white background visually replacing the scan) or "invisible
  // layer" (transparent text on top → searchable document, appearance
  // intact - the equivalent of Acrobat's "image + hidden text").
  const runOcr = useCallback(async (opts: { lang: OcrLang; scope: 'page' | 'doc'; mode: 'editable' | 'invisible' }) => {
    setOcrDialog(false)
    if (!pdfDoc || ocrRunning) return
    setOcrRunning(true); setOcrResultMsg(null); setOcrPct(0)
    setOcrStatus(t('pdf_ocr_preparing', { defaultValue: 'Préparation de la page…' }))
    try {
      const metas = (docData?.pages ?? []).filter(p => p.source_index != null && p.source_index < pdfDoc.numPages)
      const targets = opts.scope === 'doc'
        ? metas.map(p => ({ n: p.page_number, src: p.source_index as number, rot: p.rotation, w: p.width }))
        : hasSourcePage ? [{ n: currentPage, src: srcIdx as number, rot: dbRot, w: basePageW }] : []
      if (!targets.length) {
        setOcrResultMsg(t('pdf_ocr_no_source', { defaultValue: 'Aucune page numérisée à reconnaître.' }))
        return
      }
      let total = 0
      const nb = targets.length
      for (let i = 0; i < nb; i++) {
        const tgt = targets[i]
        const pagePrefix = nb > 1 ? `${t('pdf_page', { defaultValue: 'Page' })} ${i + 1}/${nb} - ` : ''
        const page = await pdfDoc.getPage(tgt.src + 1)
        // Target ~2000 px wide for good accuracy without blowing up memory.
        const ocrScale = Math.min(3, Math.max(1.6, 2000 / (tgt.w || 595)))
        // Only force a rotation on the viewport if it differs from the
        // page's (pdf.js v6: an explicit `rotation` parameter can invalidate the
        // rendering channel already open for this page).
        const rot = (((page.rotate + tgt.rot) % 360) + 360) % 360
        const vp = rot === page.rotate ? page.getViewport({ scale: ocrScale }) : page.getViewport({ scale: ocrScale, rotation: rot })
        const cv = document.createElement('canvas')
        cv.width = Math.round(vp.width); cv.height = Math.round(vp.height)
        const ctx = cv.getContext('2d')
        if (!ctx) throw new Error('canvas 2d indisponible')
        ctx.fillStyle = '#ffffff'; ctx.fillRect(0, 0, cv.width, cv.height)
        // Off-screen: `canvas: null` + 'print' intent → separate rendering channel.
        // (pdf.js v6 associates one channel per page/intent: reusing the
        // 'display' intent would make the worker paint INTO the main canvas.)
        await page.render({ canvas: null, canvasContext: ctx, viewport: vp, intent: 'print' }).promise
        const res = await recognizeImage(cv, opts.lang, (status, p) => {
          setOcrStatus(pagePrefix + ocrStatusLabel(status))
          setOcrPct(Math.round(((i + p) / nb) * 100))
        })
        const now = new Date().toISOString()
        // One element per recognised LINE: natural editing and lighter pages.
        const newAnns: Annotation[] = res.lines
          .filter(l => l.confidence >= 30 && l.text.trim().length > 0)
          .map(l => {
            const x = l.x0 / ocrScale, y = l.y0 / ocrScale
            const width = Math.max(4, (l.x1 - l.x0) / ocrScale)
            const height = Math.max(6, (l.y1 - l.y0) / ocrScale)
            return {
              id: uid(), type: 'text', page: tgt.n,
              x, y, width: width + 4, height,
              content: l.text, fontSize: Math.max(5, +(height * 0.78).toFixed(1)),
              fontFamily: 'Helvetica', color: '#111111', bold: false, italic: false, align: 'left',
              ...(opts.mode === 'editable' ? { backgroundColor: '#ffffff' } : { invisible: true }),
              createdAt: now,
            } as Annotation
          })
        total += newAnns.length
        if (!newAnns.length) continue
        if (tgt.n === currentPage) {
          snapshot()
          setAnnotations(prev => [...prev, ...newAnns])
          setDirty(true)
        } else {
          // Other page: merge with its persisted annotations, then save.
          try {
            const r = await pdfWriterApi.getPage(id!, tgt.n)
            const existing = (r.data.annotations as Annotation[]) ?? []
            await pdfWriterApi.savePage(id!, tgt.n, { annotations: [...existing, ...newAnns] })
          } catch { /* page unreachable: skipped */ }
        }
      }
      qc.invalidateQueries({ queryKey: ['pdf-page', id] })
      setOcrResultMsg(total
        ? t('pdf_ocr_done_lines', { defaultValue: '{{count}} ligne(s) de texte reconnue(s) et insérée(s).', count: total })
        : t('pdf_ocr_empty', { defaultValue: 'Aucun texte n’a été détecté.' }))
    } catch (err) {
      console.error('[OCR]', err)
      setOcrResultMsg(t('pdf_ocr_error', { defaultValue: 'La reconnaissance a échoué. Réessayez.' }))
    } finally {
      setOcrRunning(false)
    }
  }, [pdfDoc, currentPage, ocrRunning, snapshot, ocrStatusLabel, t, docData?.pages, hasSourcePage, srcIdx, dbRot, basePageW, id, qc])

  // Releases the OCR worker (and the WASM core) when the editor unmounts.
  useEffect(() => () => { disposeOcr() }, [])

  // ── Interactions canvas ───────────────────────────────────────────────────

  const {
    handleCanvasMouseDown, handleCanvasMouseMove, handleCanvasMouseUp,
  } = useCanvasInteractions({
    drawCanvasRef, freehandRef, scale, selectedColor, pageW, pageH, annotationsRef, bboxOf, shiftRef,
    coordsFromEvent, activeTool, pendingSigRef, addAnnotation, currentPage, pxToPoint, setActiveTool,
    annotations, hitTestR, toggleSel, selectedIds, selectOnly, dragOrigRef, elDragRef, clearSel,
    marqueeStartRef, setDrawing, setShapeStart, fontSize, t, fontFamily, snapshot, setEditingTextId,
    activeStamp, customStampText, customStampColor, dragSnappedRef, updateAnn, rotationOf, setGuides,
    setAnnotations, setDirty, setMarquee, drawing, shapeStart, setShapeDraft, setSelectedIds,
    shapeDraft,
  })

  // ── SVG rendering of the annotations ─────────────────────────────────────────────

  const {
    renderAnnotations,
  } = buildAnnotationRenderers({
    selectedIds, annotations, rotationOf, bboxOf, scale, activeTool, toggleSel, t,
  })

  // ── Resize handles / selection frames ─────────────────────
  const {
    renderResizeHandles, renderShapeDraft, renderGuides, renderMarquee,
  } = buildOverlayRenderers({
    activeTool, selectedIds, scale, annotations, bboxOf, selectedId, rotationOf, coordsFromEvent,
    elDragRef, pxToPoint, t, startResize, shapeDraft, selectedColor, guides, pageH, pageW, marquee,
  })

  // ── Outil cursor ──────────────────────────────────────────────────────────
  const panActive = handTool || spaceDown
  const canvasCursor = useMemo(() => {
    if (panActive)                    return panning ? 'grabbing' : 'grab'
    if (activeTool === 'select')      return 'default'
    if (activeTool === 'text')        return 'text'
    if (activeTool === 'signature')   return 'copy'
    return 'crosshair'
  }, [activeTool, panActive, panning])

  // ── Selected annotation properties panel ──────────────────────────────
  const selectedAnn = annotations.find(a => a.id === selectedId)

  // History snapshot "once per burst": sliders emit dozens
  // of changes; only capture at the start of each gesture (key +
  // 800 ms window), so Ctrl+Z undoes the whole gesture.
  const burstRef = useRef<{ key: string; at: number }>({ key: '', at: 0 })
  const snapshotOnce = useCallback((key: string) => {
    const now = Date.now()
    if (burstRef.current.key !== key || now - burstRef.current.at > 800) snapshot()
    burstRef.current = { key, at: now }
  }, [snapshot])

  // Applies a patch to the whole selection (optionally filtered by types).
  const updateSelProps = useCallback((patch: Record<string, unknown>, types?: string[], burstKey?: string) => {
    const set = new Set(selectedIds)
    if (!set.size) return
    if (burstKey) snapshotOnce(burstKey); else snapshot()
    setAnnotations(prev => prev.map(a =>
      set.has(a.id) && (!types || types.includes(a.type)) ? { ...a, ...patch } as Annotation : a))
    setDirty(true)
  }, [selectedIds, snapshot, snapshotOnce])

  // Types present in the selection (to show the right controls).
  const selTypes = useMemo(() => new Set<string>(annotations.filter(a => selectedIds.includes(a.id)).map(a => a.type)), [annotations, selectedIds])
  const selHas = (...ts: string[]) => ts.some(x => selTypes.has(x))

  // ── Signatures: save / delete / click placement ───────────
  const createSigMut = useMutation({
    mutationFn: (data: { name: string; sig_type: string; data: string }) => pdfWriterApi.createSignature(data),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['pdf-signatures'] }),
  })
  const deleteSigMut = useMutation({
    mutationFn: (sigId: string) => pdfWriterApi.deleteSignature(sigId),
    onSuccess: () => qc.invalidateQueries({ queryKey: ['pdf-signatures'] }),
  })
  // The dialog returns the chosen signature → switch to "placement" mode:
  // the next click on the page places the signature, centred under the cursor.
  const startSigPlacement = (sig: PlacedSignature) => {
    pendingSigRef.current = sig
    setShowSigPanel(false)
    setHandTool(false)
    setActiveTool('signature')
  }

  // ── Page thumbnails (rendered via the source index; drag-and-drop = reorder) ─
  const {
    pdfPanels,
  } = usePdfPanels({
    docData, id, refreshDoc, totalPages, setCurrentPage, pdfDoc, currentPage, t, rotatePagePlus90,
    deletePageMut, addPageMut, selectedAnn, selectedColor, setSelectedColor, fontFamily, setFontFamily,
    fonts, fontSize, setFontSize, selectedIds, updateSelProps, selHas, annotations, alignSelected,
    distributeSelected, deleteSelected, qc, confirm,
  })

  return renderPdfWriter({
    navigate, titleDraft, setTitleDraft, commitTitle, t, currentPage, totalPages, starMut, docData,
    trashMut, handleSave, handleExport, handlePrint, undo, redo, canUndo, canRedo, cutSelection,
    selectedIds, copySelection, pasteClipboard, clipCount, selectedId, duplicateAnn, setSelectedIds,
    annotations, deleteSelected, setActiveTool, addImageFromPicker, setShowStampPicker,
    setShowSigPanel, addPageMut, deletePageMut, rotatePagePlus90, setCurrentPage, setOcrDialog, pdfDoc,
    ocrRunning, editMode, enableEditMode, converting, zoomBy, fitToPage, fitToWidth, zoomTo,
    setZoomMenu, scale, printing, exporting, saving, dirty, setHandTool, handTool, activeTool,
    pdfPanels, scrollRef, panActive, panning, startPan, loading, canvasRef, drawCanvasRef, overlayRef,
    canvasCursor, handleCanvasMouseDown, handleCanvasMouseMove, elDragRef, marqueeStartRef,
    coordsFromEvent, pxToPoint, hitTestR, handleCanvasMouseUp, selectOnly, snapshot, setEditingTextId,
    updateAnn, setCtxMenu, renderAnnotations, renderResizeHandles, renderShapeDraft, renderGuides,
    renderMarquee, editingTextId, ctxMenu, alignSelected, distributeSelected, reorderAnn, zoomMenu,
    ocrDialog, ocrLang, setOcrLang, ocrScope, setOcrScope, ocrMode, setOcrMode, runOcr, ocrResultMsg,
    setOcrResultMsg, ocrStatus, ocrPct, showStampPicker, setActiveStamp, activeStamp, customStampText,
    setCustomStampText, customStampColor, setCustomStampColor, showSigPanel, sigsData, createSigMut,
    startSigPlacement, deleteSigMut, confirmState, handleConfirm, handleCancel,
  })
}