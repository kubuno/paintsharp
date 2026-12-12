import { useTranslation } from 'react-i18next'
import { useParams, useNavigate } from 'react-router-dom'
import { useQueryClient, useQuery, useMutation } from '@tanstack/react-query'
import { apexApi, type VectorPageData, type VectorElement, type TextElement } from '../api'
import { useState, useEffect, useRef, useCallback } from 'react'
import { type MenuDropdownPos } from '@ui'
import { type RawSample, StrokeStabilizer } from './apexFreehand'
import { ApexEmbed, FreehandOpts } from './editor/embed'
import { C, CanvasState, PenProgress, SHAPES_MENU, ShapeEntry, Tool, makePage1, measureText, newId } from './editor/common'
import { migrateGroups } from './editor/tree'
import { NodeHit } from './editor/render'
import { SnapCand, SnapGuide } from './editor/snap'
import { useEditActions } from './editor/hooks/useEditActions'
import { useSymmetry } from './editor/hooks/useSymmetry'
import { useSelectionActions } from './editor/hooks/useSelectionActions'
import { usePathOperations } from './editor/hooks/usePathOperations'
import { useImageImport } from './editor/hooks/useImageImport'
import { useTraceDialog } from './editor/hooks/useTraceDialog'
import { useNodeEditing } from './editor/hooks/useNodeEditing'
import { useCanvasRender } from './editor/hooks/useCanvasRender'
import { useCanvasMouse } from './editor/hooks/useCanvasMouse'
import { useKeyboard } from './editor/hooks/useKeyboard'
import { buildOptionsBars } from './editor/hooks/buildOptionsBars'
import { buildApexPanels } from './editor/hooks/buildApexPanels'
import { renderApexEditor } from './editor/hooks/renderApexEditor'
export type { ApexEmbed } from './editor/embed'

export default function ApexEditorPage({ embed }: { embed?: ApexEmbed } = {}) {
  const embedded = !!embed
  const { t } = useTranslation('paintsharp')
  const { id: routeId } = useParams<{ id: string }>()
  const projectId = embedded ? undefined : routeId
  const navigate          = useNavigate()
  const qc                = useQueryClient()

  const { data: project } = useQuery({
    queryKey: ['apex-project', projectId],
    queryFn:  () => apexApi.getProject(projectId!).then(r => r.data),
    enabled:  !!projectId,
  })

  // ── Editable title (standard WorkspaceShell) - synced from the project ────
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (project?.title != null) setTitleDraft(project.title) }, [project?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => apexApi.updateProject(projectId!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['apex-project', projectId] }) },
  })
  const starMut = useMutation({
    mutationFn: (is_starred: boolean) => apexApi.updateProject(projectId!, { is_starred }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['apex-project', projectId] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => apexApi.trashProject(projectId!),
    onSuccess: () => { navigate('/paintsharp/apex') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== project?.title) renameMut.mutate(v)
    else if (!v && project?.title) setTitleDraft(project.title)
  }

  const [currentPageIdx, setCurrentPageIdx] = useState(0)
  const [pageData, setPageData] = useState<VectorPageData>(makePage1())
  const [pageId, setPageId]     = useState<string | null>(null)

  // ── Reliable autosave ────────────────────────────────────────────────────────
  // Saves 1.5 s after the last edit (debounce) + flushes on page switch and on
  // close/navigation. (The old 30 s interval restarted on every keystroke, so it
  // never fired during continuous editing.)
  const savePageDataRef = useRef(pageData)
  const pageIdRef   = useRef(pageId)
  const dirtyRef    = useRef(false)
  const skipSaveRef = useRef(false)
  const savingRef   = useRef(false)
  const saveTimer   = useRef<ReturnType<typeof setTimeout> | null>(null)
  const [saveState, setSaveState] = useState<'saved' | 'saving' | 'error'>('saved')
  useEffect(() => { pageIdRef.current = pageId }, [pageId])

  const flushSave = useCallback(() => {
    if (saveTimer.current) { clearTimeout(saveTimer.current); saveTimer.current = null }
    if (embedded) {
      if (dirtyRef.current) { dirtyRef.current = false; embed!.onCommit(savePageDataRef.current) }
      return
    }
    if (!dirtyRef.current || !projectId || !pageIdRef.current) return
    // One request at a time: a second PUT racing the first could land out of order
    // and resurrect stale content. The dirty flag survives, so we retry below.
    if (savingRef.current) return
    const snapshot = savePageDataRef.current
    savingRef.current = true
    setSaveState('saving')
    apexApi.savePage(projectId, pageIdRef.current, snapshot)
      .then(() => {
        // Only consider the document clean if nothing changed mid-flight.
        if (savePageDataRef.current === snapshot) dirtyRef.current = false
        setSaveState('saved')
      })
      .catch(() => {
        // Stay dirty and surface it: the safety interval retries until it lands.
        setSaveState('error')
      })
      .finally(() => { savingRef.current = false })
  }, [projectId, embedded]) // eslint-disable-line react-hooks/exhaustive-deps
  const centeredRef             = useRef(false)

  const { data: pagesRes } = useQuery({
    queryKey: ['apex-pages', projectId],
    queryFn:  () => apexApi.listPages(projectId!).then(r => r.data),
    enabled:  !!projectId,
  })

  const canvasRef   = useRef<HTMLCanvasElement>(null)
  const [cs, setCs] = useState<CanvasState>({ zoom: 1, panX: 40, panY: 40 })

  // Center artboard once after page data loads
  const centerArtboard = useCallback((data: VectorPageData) => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ab = data.artboards[0]
    if (!ab) return
    const { width: cw, height: ch } = canvas.getBoundingClientRect()
    if (!cw || !ch) return
    const padding = 60
    const zoom = Math.min(
      (cw - padding * 2) / ab.width,
      (ch - padding * 2) / ab.height,
      1,
    )
    const panX = (cw - ab.width * zoom) / 2 - ab.x * zoom
    const panY = (ch - ab.height * zoom) / 2 - ab.y * zoom
    setCs({ zoom, panX, panY, rot: 0 })   // "Fit" also resets the view rotation
  }, [])

  // Embedded: seed the scene from memory once (no server page to load).
  useEffect(() => {
    if (!embedded) return
    const data = embed!.initialData ?? {
      artboards: [{ id: newId(), name: 'Frame', x: 0, y: 0, width: embed!.width, height: embed!.height, background: 'transparent' }],
      elements: [], guides: [],
    }
    skipSaveRef.current = true
    setPageData(data)
    centeredRef.current = false
    setTimeout(() => { centerArtboard(data); centeredRef.current = true }, 30)
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (embedded || !pagesRes?.pages?.length || !projectId) return
    const pages = pagesRes.pages
    const page  = pages[Math.min(currentPageIdx, pages.length - 1)]
    if (!page) return
    flushSave()                    // save the previous page before switching
    setPageId(page.id)
    pageIdRef.current = page.id
    centeredRef.current = false
    apexApi.getPage(projectId, page.id).then(r => {
      const data = migrateGroups(r.data.data ?? makePage1())
      skipSaveRef.current = true   // this setPageData is a load, not an edit
      setPageData(data)
      setTimeout(() => {
        if (!centeredRef.current) { centerArtboard(data); centeredRef.current = true }
      }, 50)
    })
  }, [pagesRes, currentPageIdx, projectId, centerArtboard, flushSave])

  // Auto-center on first mount if no pages yet
  useEffect(() => {
    if (centeredRef.current) return
    const id = requestAnimationFrame(() => {
      if (!centeredRef.current) { centerArtboard(pageData); centeredRef.current = true }
    })
    return () => cancelAnimationFrame(id)
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // Debounced save on every change (except right after a load).
  useEffect(() => {
    savePageDataRef.current = pageData
    if (skipSaveRef.current) { skipSaveRef.current = false; return }
    dirtyRef.current = true
    if (saveTimer.current) clearTimeout(saveTimer.current)
    saveTimer.current = setTimeout(() => flushSave(), 1500)
  }, [pageData, flushSave])

  // Periodic safety net + flush on close/unmount.
  useEffect(() => {
    const safety = setInterval(flushSave, 15_000)
    const onUnload = () => flushSave()
    window.addEventListener('beforeunload', onUnload)
    return () => {
      clearInterval(safety)
      window.removeEventListener('beforeunload', onUnload)
      flushSave()
    }
  }, [flushSave])

  const [tool, setTool]           = useState<Tool>('select')
  const [selectedIds, setSelectedIds] = useState<string[]>([])

  // Grouped shape picker (Affinity-style): the last chosen entry drives both
  // the toolbar button icon and what the 'shape' tool creates. Rectangle by default.
  const [curShape, setCurShape] = useState<ShapeEntry>(SHAPES_MENU[0])
  const curShapeRef = useRef(curShape)
  useEffect(() => { curShapeRef.current = curShape }, [curShape])
  const [shapeMenuPos, setShapeMenuPos] = useState<MenuDropdownPos | null>(null)

  // Active fill/stroke paint - the default colours new shapes inherit (Illustrator
  // style), driven by the tool-rail swatches and persisted across sessions.
  const [curFill, setCurFill]     = useState<string>(() => localStorage.getItem('apex:fill')   ?? '#4a90d9')
  const [curStroke, setCurStroke] = useState<string>(() => localStorage.getItem('apex:stroke') ?? '#1a1a1a')
  const curFillRef   = useRef(curFill)
  const curStrokeRef = useRef(curStroke)
  useEffect(() => { curFillRef.current = curFill; try { localStorage.setItem('apex:fill', curFill) } catch { /* quota */ } }, [curFill])
  useEffect(() => { curStrokeRef.current = curStroke; try { localStorage.setItem('apex:stroke', curStroke) } catch { /* quota */ } }, [curStroke])

  // Pen tool state - use ref for non-stale access in event handlers
  const penRef = useRef<PenProgress | null>(null)
  const [penProgress, setPenProgress_] = useState<PenProgress | null>(null)
  const setPenProgress = (p: PenProgress | null) => {
    penRef.current = p
    setPenProgress_(p)
  }
  // Select a predefined shape from the grouped picker.
  const pickShape = (entry: ShapeEntry) => {
    setPenProgress(null)
    setCurShape(entry)
    setTool(entry.tool)
  }

  const dragRef = useRef<{
    type:       'pan' | 'move' | 'create' | 'resize' | 'rotate' | 'radius' | 'marquee' | 'nodemarquee' | 'node' | 'viewrotate' | 'gradient' | 'freehand' | 'newguide' | 'guide' | 'symcenter'
    startX:     number
    startY:     number
    canvasX:    number
    canvasY:    number
    handleIdx?: number
    snapshot?:  VectorElement
    newEl?:     VectorElement
    shape?:     Tool              // shape being created (rect/ellipse/line/polygon/star)
    moves?:     VectorElement[]   // full snapshots of all moved elements
    cx?:        number   // rotate pivot (canvas coords)
    cy?:        number
    startRot?:  number
    startAng?:  number
    moved?:     boolean
    nodeHit?:   NodeHit            // node-editing: which anchor/handle is being dragged
    nodeGroup?: number[]          // all selected anchor indices to move together
    breakSym?:  boolean           // alt-drag a handle → break tangent symmetry
    w0x?:       number            // viewrotate: world point under the viewport centre
    w0y?:       number
    gradHandle?: 'start' | 'end' | number   // gradient editing: endpoint or stop index
    guideType?: 'h' | 'v'          // ruler-guide being created / dragged
    guideId?:   string
    symTargets?: string[]          // sym sources whose centre is being dragged ([] = drawing-mode centre)
    snapTg?:    { xs: SnapCand[]; ys: SnapCand[] }  // snap targets cached at drag start
    dupIds?:    string[]           // alt-drag duplicate: ids of the live clones
    origIds?:   string[]           // alt-drag duplicate: the original selection
    symPtInv?:  (x: number, y: number) => { x: number; y: number }  // grabbed a clone → map pointer to its source frame
    rotates?:   VectorElement[]    // multi-element rotate (container unit): snapshots to spin around cx/cy
    scales?:    VectorElement[]    // container unit resize: subtree snapshots to scale
    resizeCtx?: { px: number; py: number; ang: number; lx: number; ly: number; lw: number; lh: number; handle: number }  // oriented box + grabbed handle
  } | null>(null)
  // Direct-selection can hold MULTIPLE anchors at once (Shift-click to extend);
  // node-type conversions apply to exactly this set, never to the whole path.
  const [nodeSel, setNodeSel] = useState<number[]>([])
  const nodeSelRef = useRef<number[]>([])
  useEffect(() => { nodeSelRef.current = nodeSel }, [nodeSel])
  const [marquee, setMarquee] = useState<{ x: number; y: number; w: number; h: number } | null>(null)
  const marqueeRef = useRef<{ x: number; y: number } | null>(null)            // marquee origin
  const marqueeRectRef = useRef<{ x: number; y: number; w: number; h: number } | null>(null)

  // ── Snapping & smart guides ───────────────────────────────────────
  const [snapOn, setSnapOn]   = useState(true)        // smart snapping (objects/artboard/guides)
  const [gridOn, setGridOn]   = useState(false)       // grid overlay + grid snapping
  const gridSize              = 20
  const snapOnRef = useRef(snapOn); useEffect(() => { snapOnRef.current = snapOn }, [snapOn])
  const gridOnRef = useRef(gridOn); useEffect(() => { gridOnRef.current = gridOn }, [gridOn])
  // Active smart-guide lines (world coords) drawn while dragging.
  const [guides, setGuides] = useState<{ vx: SnapGuide[]; hy: SnapGuide[] }>({ vx: [], hy: [] })
  // Tangent-snap contact point (where two outlines kiss), shown while dragging.
  const [snapTouch, setSnapTouch] = useState<{ x: number; y: number } | null>(null)
  const snapTouchRef = useRef<{ x: number; y: number } | null>(null)

  // ── View options: rulers, user guides, outline mode ───────────────
  const [rulersOn, setRulersOn]         = useState(() => localStorage.getItem('apex:rulers') !== '0')
  const [guidesOn, setGuidesOn]         = useState(true)
  const [guidesLocked, setGuidesLocked] = useState(false)
  const [outlineMode, setOutlineMode]   = useState(false)
  useEffect(() => { localStorage.setItem('apex:rulers', rulersOn ? '1' : '0') }, [rulersOn])
  const rulersOnRef     = useRef(rulersOn);     useEffect(() => { rulersOnRef.current = rulersOn }, [rulersOn])
  const guidesOnRef     = useRef(guidesOn);     useEffect(() => { guidesOnRef.current = guidesOn }, [guidesOn])
  const guidesLockedRef = useRef(guidesLocked); useEffect(() => { guidesLockedRef.current = guidesLocked }, [guidesLocked])
  // Guide being dragged out of a ruler (world position), previewed dashed.
  const [tempGuide, setTempGuide] = useState<{ type: 'h' | 'v'; position: number } | null>(null)
  // Middle-button panning → show the closed-hand cursor for the duration.
  const [midPan, setMidPan] = useState(false)

  // ── Freehand tools (pencil / brush) : stabilized capture + options ──────────
  // `pen` marks a stylus stroke → pressure drives the brush width.
  const freehandRef = useRef<{ samples: RawSample[]; stab: StrokeStabilizer; pen: boolean } | null>(null)
  const [freehandTick, setFreehandTick] = useState(0)   // repaint trigger while capturing

  const [fhOpts, setFhOpts] = useState<FreehandOpts>(() => {
    const defaults: FreehandOpts = { stabilizer: 50, pencilWidth: 3, brushSize: 14, brushDynamics: 60, color: '#1a1a1a' }
    try { return { ...defaults, ...JSON.parse(localStorage.getItem('apex:freehand') ?? '{}') } } catch { return defaults }
  })
  useEffect(() => { localStorage.setItem('apex:freehand', JSON.stringify(fhOpts)) }, [fhOpts])
  const fhOptsRef = useRef(fhOpts); useEffect(() => { fhOptsRef.current = fhOpts }, [fhOpts])

  // ── Layers panel UI state ────────────────────────────────────────────────────
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set())
  const [dndTarget, setDndTarget] = useState<{ id: string; zone: 'before' | 'after' | 'inside' } | null>(null)
  const dndDragId = useRef<string | null>(null)
  const [renamingId, setRenamingId] = useState<string | null>(null)
  const [renameDraft, setRenameDraft] = useState('')
  const toolRef = useRef(tool)
  const selectedIdsRef = useRef(selectedIds)
  const pageDataRef = useRef(pageData)

  // ── Mouse events ─────────────────────────────────────────────────────────────
  const csRef = useRef(cs)

  // ── Undo / redo history (reference snapshots of pageData) ───────────────────
  // Every mutation goes through `setPageData(prev => ({ ...prev, … }))` and
  // builds fresh element objects - the same immutability contract the WeakMap
  // render caches rely on. Snapshots can therefore share structure: storing the
  // reference is enough, no structuredClone of the whole document (which used to
  // copy every embedded image data-URL on EVERY undoable action).
    const {
    past, pushHistory, undo, redo, clipboard, pasteInPlaceRef, pasteHandledRef, reorder, align, distribute,
    flip, duplicateSel, mirrorDlg, setMirrorDlg, mirrorAxis, setMirrorAxis, mirrorAngle, setMirrorAngle,
    radialDlg, setRadialDlg, radialCount, setRadialCount, radialRadius, setRadialRadius, gridDlg, setGridDlg,
    gridRows, setGridRows, gridCols, setGridCols, gridGapX, setGridGapX, gridGapY, setGridGapY, applyMirror,
    applyRadial, applyGrid, mirrorRepeatSel,
  } = useEditActions({
    pageDataRef, selectedIdsRef, setPageData, setSelectedIds, t,
  })


  // ── SYMMETRY CONTAINER (a layer-dock object that reflects its children) ───────
  // Drawing mode: new strokes drop into a live symmetry container. Its CENTRE is a
  // movable on-canvas handle; radial count is free (2-72).
    const {
    symLive, setSymLive, symCount, setSymCount, symCenter, setSymCenter, symBoxClone, setSymBoxClone,
    symBoxCloneRef, hoverAngle, setHoverAngle, hoverAngleRef, angleDlg, setAngleDlg, distortDlg,
    setDistortDlg, symDlg, setSymDlg, symRef, activeSymContext, placeInDrawSym, createSymmetry, updateSym,
    releaseSym,
  } = useSymmetry({
    pageData, pageDataRef, pushHistory, selectedIdsRef, setPageData, setSelectedIds, t,
  })


    const {
    copySel, pasteSel, deleteSel, selectAll, cutSel, copyForKubuno, pasteInPlace, lockSel, unlockAll, hideSel,
    showAll, rotate90, zoom100, zoomToSel, clearGuides, soloLayer, groupSel, ungroupSel, makeClipMask,
    releaseClipMask, reparent, renameEl, newFolder, selectFromPanel, toggleCollapse,
  } = useSelectionActions({
    canvasRef, clipboard, pageDataRef, pushHistory, selectedIdsRef, setCollapsedGroups, setCs, setNodeSel,
    setPageData, setSelectedIds, t,
  })


  // ── Convert shape(s) to editable path ────────────────────────────────────────
    const {
    convertToPath, mergeSel, pathfinder, pathfinderX, joinSel, distortBaseRef, applyDistort, openDistort,
    averageNodes, simplifySel, smoothSel, outlineStrokeSel, offsetSel,
  } = usePathOperations({
    nodeSelRef, pageDataRef, pushHistory, selectedIdsRef, setDistortDlg, setNodeSel, setPageData,
    setSelectedIds, t,
  })


  // ── Raster images: import (core image picker / drag-and-drop) + vectorisation ──
    const {
    importImageFiles, importSvgFiles, importImageFromPicker, pasteSmart,
  } = useImageImport({
    canvasRef, csRef, pageDataRef, pasteHandledRef, pasteInPlace, pasteInPlaceRef, pasteSel, pushHistory,
    setPageData, setSelectedIds, t,
  })


  // ── Export dialog (format / scope / preview) - see ApexExportDialog below ────
    const {
    exportDlg, setExportDlg, traceDlg, setTraceDlg, traceOpts, patchTrace, traceOcr, setTraceOcr, traceBusy,
    traceErr, tracePrev, tracePrevBusy, traceCount, prevView, setPrevView, tracePayloadRef, PREV_BOX,
    fitPreview, applyTrace,
  } = useTraceDialog({
    pageDataRef, pushHistory, setPageData, setSelectedIds, t,
  })


  // ── Delete the selected node (direct-selection tool) ─────────────────────────
    const {
    deleteNode, setAnchorType, activeAnchorType, optToolLabel, applyCornerAngle, onCanvasDoubleClick, ctx,
    onCanvasContextMenu,
  } = useNodeEditing({
    align, canvasRef, convertToPath, copyForKubuno, copySel, csRef, curShape, cutSel, deleteSel, duplicateSel,
    flip, groupSel, joinSel, makeClipMask, mergeSel, nodeSel, nodeSelRef, openDistort, outlineStrokeSel,
    pageData, pageDataRef, pasteSmart, pathfinder, pathfinderX, pushHistory, releaseClipMask, reorder,
    selectAll, selectedIds, selectedIdsRef, setAngleDlg, setHoverAngle, setNodeSel, setPageData,
    setSelectedIds, setTool, simplifySel, smoothSel, t, tool, toolRef, undo, ungroupSel,
  })


  // ── Commit pen path ──────────────────────────────────────────────────────────
    const {
    commitPenPath,
  } = useCanvasRender({
    canvasRef, cs, curFillRef, curStrokeRef, fhOpts, freehandRef, freehandTick, gridOn, gridSize, guides,
    guidesOn, hoverAngle, marquee, nodeSel, outlineMode, pageData, penProgress, penRef, placeInDrawSym,
    pushHistory, rulersOn, selectedIds, setCs, setPageData, setPenProgress, setSelectedIds, setTool,
    snapTouch, symBoxClone, symCenter, symCount, symLive, t, tempGuide, tool,
  })

    const {
    onMouseDown, onMouseMove, onMouseUp,
  } = useCanvasMouse({
    activeSymContext, canvasRef, commitPenPath, cs, csRef, curFillRef, curShapeRef, curStrokeRef, dragRef,
    fhOptsRef, freehandRef, gridOnRef, gridSize, guidesLockedRef, guidesOnRef, hoverAngleRef, marqueeRectRef,
    marqueeRef, nodeSelRef, pageData, pageDataRef, past, penRef, placeInDrawSym, pushHistory, rulersOnRef,
    selectedIds, selectedIdsRef, setCs, setFreehandTick, setGuides, setHoverAngle, setMarquee, setMidPan,
    setNodeSel, setPageData, setPenProgress, setSelectedIds, setSnapTouch, setSymBoxClone, setSymCenter,
    setTempGuide, setTool, snapOnRef, snapTouchRef, symBoxClone, symBoxCloneRef, symRef, t, tool, toolRef,
  })


  // ── Keyboard ─────────────────────────────────────────────────────────────────
    useKeyboard({
    averageNodes, centerArtboard, commitPenPath, copySel, deleteNode, deleteSel, dragRef, duplicateSel,
    freehandRef, groupSel, hideSel, joinSel, lockSel, makeClipMask, nodeSelRef, pageDataRef, pasteHandledRef,
    pasteInPlace, pasteInPlaceRef, pasteSel, penRef, pushHistory, redo, releaseClipMask, reorder, selectAll,
    selectedIdsRef, setCs, setCurShape, setFreehandTick, setPageData, setPenProgress, setRulersOn,
    setSelectedIds, setTool, showAll, toolRef, undo, ungroupSel, unlockAll, zoom100,
  })


  const [spaceDown, setSpaceDown] = useState(false)
  useEffect(() => {
    const kd = (e: KeyboardEvent) => { if (e.key === ' ' && e.target === document.body) { e.preventDefault(); setSpaceDown(true) } }
    const ku = (e: KeyboardEvent) => { if (e.key === ' ') setSpaceDown(false) }
    window.addEventListener('keydown', kd)
    window.addEventListener('keyup', ku)
    return () => { window.removeEventListener('keydown', kd); window.removeEventListener('keyup', ku) }
  }, [])

  const effectiveTool = spaceDown ? 'hand' : tool

  const selectedEl = selectedIds.length === 1
    ? pageData.elements.find(e => e.id === selectedIds[0]) ?? null
    : null

  function updateSelected(patch: Partial<VectorElement>) {
    if (!selectedEl) return
    setPageData(prev => ({
      ...prev,
      elements: prev.elements.map(el =>
        el.id === selectedEl.id ? { ...el, ...patch } as VectorElement : el,
      ),
    }))
  }

  // Update a text element and re-measure its bounding box.
  function updateText(patch: Partial<TextElement>) {
    if (!selectedEl || selectedEl.type !== 'text') return
    const merged = { ...(selectedEl as TextElement), ...patch }
    const m = measureText(merged)
    updateSelected({ ...patch, w: m.w, h: m.h } as Partial<VectorElement>)
  }

  const pages = pagesRes?.pages ?? []

  const cursor = midPan ? 'grabbing'
    : effectiveTool === 'hand' ? 'grab'
    : effectiveTool === 'pen' || effectiveTool === 'pencil' || effectiveTool === 'brush' ? 'crosshair'
    : effectiveTool === 'eyedropper' ? 'copy'
    : effectiveTool === 'zoom' ? 'zoom-in'
    : effectiveTool === 'rotateview' ? 'grab'
    : effectiveTool === 'select' || effectiveTool === 'node' ? 'default'
    : 'crosshair'

  if (!projectId && !embedded) return null

  // Reusable property sections (used by single- and multi-selection views).
  const propBtnCls = 'flex items-center justify-center rounded transition-colors hover:brightness-150'
  const propBtnStyle = { width: 28, height: 24, background: '#2a2a2a', color: C.textDim } as React.CSSProperties
    const {
    alignSection, distributeSection, arrangeSection, deleteSection, barContext,
  } = buildOptionsBars({
    align, deleteSel, distribute, duplicateSel, fhOpts, flip, groupSel, offsetSel, outlineStrokeSel, pageData,
    pathfinder, pathfinderX, propBtnCls, propBtnStyle, reorder, selectedIds, setFhOpts, setTraceDlg,
    simplifySel, smoothSel, t, tool, ungroupSel, updateSelected,
  })


    const {
    apexPanels,
  } = buildApexPanels({
    alignSection, arrangeSection, collapsedGroups, convertToPath, ctx, deleteSection, deleteSel,
    distributeSection, dndDragId, dndTarget, duplicateSel, groupSel, newFolder, pageData, releaseSym,
    renameDraft, renameEl, renamingId, reorder, reparent, selectedEl, selectedIds, selectFromPanel,
    setDndTarget, setPageData, setRenameDraft, setRenamingId, setSymDlg, soloLayer, t, toggleCollapse, tool,
    ungroupSel, updateSelected, updateText,
  })


  // Embedded inside another editor → swap the (non-nestable) WorkspaceShell for a
  // bare shell that takes the same props. All tools/panels stay identical.
    return renderApexEditor({
    activeAnchorType, align, angleDlg, apexPanels, applyCornerAngle, applyDistort, applyGrid, applyMirror,
    applyRadial, applyTrace, barContext, canvasRef, centerArtboard, clearGuides, commitTitle, convertToPath,
    copyForKubuno, copySel, createSymmetry, cs, csRef, ctx, curFill, currentPageIdx, curShape, cursor,
    curStroke, cutSel, deleteSel, distortBaseRef, distortDlg, distribute, duplicateSel, embed, embedded,
    exportDlg, fitPreview, flip, flushSave, gridCols, gridDlg, gridGapX, gridGapY, gridOn, gridRows, groupSel,
    guidesLocked, guidesOn, hideSel, importImageFiles, importImageFromPicker, importSvgFiles, lockSel,
    makeClipMask, mergeSel, mirrorAngle, mirrorAxis, mirrorDlg, mirrorRepeatSel, navigate, nodeSel, offsetSel,
    onCanvasContextMenu, onCanvasDoubleClick, onMouseDown, onMouseMove, onMouseUp, optToolLabel, outlineMode,
    outlineStrokeSel, pageData, pageDataRef, pageId, pages, pagesRes, past, pasteSmart, patchTrace,
    pathfinder, penProgress, pickShape, PREV_BOX, prevView, project, projectId, qc, radialCount, radialDlg,
    radialRadius, redo, releaseClipMask, releaseSym, reorder, rotate90, rulersOn, selectAll, selectedEl,
    selectedIds, setAnchorType, setAngleDlg, setCs, setCurFill, setCurrentPageIdx, setCurStroke,
    setDistortDlg, setExportDlg, setGridCols, setGridDlg, setGridGapX, setGridGapY, setGridOn, setGridRows,
    setGuidesLocked, setGuidesOn, setMirrorAngle, setMirrorAxis, setMirrorDlg, setOutlineMode, setPageData,
    setPenProgress, setPrevView, setRadialCount, setRadialDlg, setRadialRadius, setRulersOn, setShapeMenuPos,
    setSnapOn, setSymCount, setSymDlg, setSymLive, setTitleDraft, setTool, setTraceDlg, setTraceOcr,
    shapeMenuPos, showAll, simplifySel, smoothSel, snapOn, starMut, symCount, symDlg, symLive, t, titleDraft,
    tool, traceBusy, traceCount, traceDlg, traceErr, traceOcr, traceOpts, tracePayloadRef, tracePrev,
    tracePrevBusy, trashMut, undo, ungroupSel, unlockAll, updateSelected, updateSym, zoom100, zoomToSel,
  })

}
