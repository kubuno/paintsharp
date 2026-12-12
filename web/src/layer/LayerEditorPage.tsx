import { useEffect, useRef, useState } from 'react'
import { useParams, useNavigate } from 'react-router-dom'
import { useDebouncedAutosave } from '../shared/useAutosave'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Brush, Crop, Layers, Undo2, Redo2, Download, ZoomIn, ZoomOut, Check, RotateCcw, PenTool, Pencil, Fingerprint, PanelRight, Star, X } from 'lucide-react'
import { FontSizeField, MenuDropdown } from '@ui'
import { layerApi, type LayerStructureItem } from '../api'
import { C, DockArea, Navigator, OptNum, EditorShell, paintsharpMenus, useContextMenu, type CtxItem, type DockController } from '../ui'
import { EmbedShell } from '../shell/EmbedShell'
import { FILTER_GROUPS, type FilterDef } from './layerFilters'
import { ToolRail } from './tools/ToolRail'
import { legacyForTool, toolForLegacy } from './tools/legacyBridge'
import { toolForKeystroke, ALL_TOOL_IDS } from './tools/helpers'
import { getTool, registeredTools } from './tools/handlers'
import type { ToolId } from './tools/types'
import { ColorSwatches } from './tools/ColorSwatches'
import { findInTree, leaves } from './model/tree'
import { FONT_FAMILIES, ZOOM_PRESETS } from './model/constants'
import { VERT_COMP, VERT_DISP, FRAG_COMPOSITE, FRAG_DISPLAY, FRAG_ADJUST } from './renderer/shaders'
import { glProg, glVAO, glFB } from './renderer/glUtils'
import { BRUSH_PRESETS, DEFAULT_BRUSH, extractDyn, type BrushPreset, type BrushDyn } from './paint/brushPresets'
import { ADJUST_ZERO, adjustIsZero, applyAdjustments, type Adjust } from './imaging/adjustments'
import { FILTER_ZERO, filterIsZero, applyFilters, type Filter } from './imaging/filters'
import { makeHistory } from './editor/history'
import { makeGlCore } from './editor/glCore'
import { makeAdjust } from './editor/adjust'
import { makeView } from './editor/view'
import { makeSelection } from './editor/selection'
import { makeFreeTransform } from './editor/freeTransform'
import { makeToolBridge } from './editor/toolBridge'
import { makeStrokeTex } from './editor/strokeTex'
import { makeBrushInput } from './editor/brushInput'
import { makePointer } from './editor/pointer'
import { makeLayerOps } from './editor/layerOps'
import type { EditorState, EditorApi } from './editor/context'
import type { Tool, LayerKindFilter, LayerEmbed, UndoEntry } from './editor/types'
import { newId } from './editor/helpers'
import { LayersPanel } from './editor/LayersPanel'
import { toolLabel, ToolProps, BrushTriggerThumb, BrushStudio } from './editor/ToolPanels'
import { FilterDialog, AdjustmentsPanel, FiltersPanel } from './editor/AdjustPanels'

export type { LayerKindFilter, LayerEmbed }

// Embedded mode (see LayerEmbed in editor/types.ts): the same editor mounted
// inside another app. This component owns the React state, refs, effects and JSX;
// the editing logic lives in editor/*.ts and is wired in through the `F` object.
export default function LayerEditorPage({ embed }: { embed?: LayerEmbed } = {}) {
  const embedded = !!embed
  const { t } = useTranslation('paintsharp')
  const { id: routeId } = useParams<{ id: string }>()
  const docId = embedded ? undefined : routeId
  const navigate = useNavigate()
  const queryClient = useQueryClient()

  const { data: doc } = useQuery({
    queryKey: ['layer-doc', docId],
    queryFn:  () => layerApi.getDoc(docId!).then(r => r.data),
    enabled:  !!docId,
  })

  // ── Editable title (standard WorkspaceShell) - synced from the document ───────
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (doc?.title != null) setTitleDraft(doc.title) }, [doc?.title])

  const renameMut = useMutation({
    mutationFn: (title: string) => layerApi.updateDoc(docId!, { title }),
    onSuccess: () => { queryClient.invalidateQueries({ queryKey: ['layer-doc', docId] }) },
  })
  const starMut = useMutation({
    mutationFn: (is_starred: boolean) => layerApi.updateDoc(docId!, { is_starred }),
    onSuccess: () => { queryClient.invalidateQueries({ queryKey: ['layer-doc', docId] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => layerApi.trashDoc(docId!),
    onSuccess: () => { navigate('/paintsharp/layer') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== doc?.title) renameMut.mutate(v)
    else if (!v && doc?.title) setTitleDraft(doc.title)
  }

  // ── UI state ──────────────────────────────────────────────────────────────
  const [layers,       setLayers]      = useState<LayerStructureItem[]>([])
  // Bumped on every pixel-level texture write & structural change → drives live
  // Layers-panel thumbnail refresh (no continuous timer; never tied to view state).
  const [thumbNonce,   setThumbNonce]  = useState(0)
  const [activeId,     setActiveId]    = useState<string | null>(null)
  // The rail speaks the full 65-tool vocabulary; the behaviours already wired in
  // this file still switch on the legacy 15-value `tool`. New tools resolve to
  // no legacy equivalent and are driven by the handler registry instead.
  const [toolId,       setToolId]      = useState<ToolId>('brush')
  const tool: Tool = legacyForTool(toolId) ?? 'select'
  const setTool = (t: Tool) => setToolId(toolForLegacy(t))
  const [brushSize,    setBrushSize]   = useState(20)
  const [brushHard,    setBrushHard]   = useState(80)
  const [brushOpac,    setBrushOpac]   = useState(100)
  const [brushPreset,  setBrushPreset] = useState<string>(DEFAULT_BRUSH.id)
  const [brushSelOpen, setBrushSelOpen] = useState(false)
  const [brushStudioOpen, setBrushStudioOpen] = useState(false)
  // Live-editable brush dynamics (Brush Studio) - seeded from the selected preset.
  const [brushDyn,     setBrushDyn]    = useState<BrushDyn>(() => extractDyn(DEFAULT_BRUSH))
  // Track whether the user manually changed the size (so a preset won't clobber it).
  const sizeTouched    = useRef(false)
  const [fgColor,      setFgColor]     = useState('#000000')
  const [bgColor,      setBgColor]     = useState('#ffffff')
  // Text tool: the in-progress text box anchored at a doc-space point (null = none).
  const [textEdit,     setTextEdit]    = useState<{ dx: number; dy: number } | null>(null)
  const [textValue,    setTextValue]   = useState('')
  const [fontFamily,   setFontFamily]  = useState('Arial')
  const [fontSize,     setFontSize]    = useState(120)   // document pixels (docs are hi-DPI)
  const textBoxRef = useRef<HTMLDivElement>(null)
  // Recently used colours (most-recent first, max 30), persisted across sessions.
  const [colorHistory, setColorHistory] = useState<string[]>(() => {
    try { return JSON.parse(localStorage.getItem('kubuno:paintsharp:colorHistory') || '[]') } catch { return [] }
  })
  const pushColorHistory = (hex: string) => {
    setColorHistory(prev => {
      const next = [hex.toLowerCase(), ...prev.filter(c => c.toLowerCase() !== hex.toLowerCase())].slice(0, 30)
      try { localStorage.setItem('kubuno:paintsharp:colorHistory', JSON.stringify(next)) } catch { /* ignore */ }
      return next
    })
  }
  /** X - exchange foreground and background, as Photoshop does. */
  const swapColors = () => { setFgColor(bgColor); setBgColor(fgColor) }
  /** D - restore the black / white defaults. */
  const resetColors = () => { setFgColor('#000000'); setBgColor('#ffffff') }
  const [viewState,    setViewState]   = useState({ zoom: 0.4, panX: 60, panY: 60 })
  const [viewRot,      setViewRot]     = useState(0) // canvas rotation in radians
  const [editLayerId,  setEditLayerId] = useState<string | null>(null)
  const [editName,     setEditName]    = useState('')
  const [undoCount,    setUndoCount]   = useState(0)
  const [redoCount,    setRedoCount]   = useState(0)
  const [webglError,   setWebglError]  = useState<string | null>(null)
  const [selection,    setSelection]   = useState<{x:number;y:number;w:number;h:number}|null>(null)
  const [hasSel,       setHasSel]      = useState(false) // a pixel selection is active
  const [pressureSens, setPressureSens] = useState(true)
  const [stabilizer,   setStabilizer]  = useState(40)   // 0..100 % smoothing
  const [brushFlow,    setBrushFlow]   = useState(Math.round(DEFAULT_BRUSH.flow * 100)) // per-dab flow %
  // Magic-wand / fill options.
  const [wandTol,      setWandTol]     = useState(32)    // colour tolerance 0..255
  const [wandContig,   setWandContig]  = useState(true)  // contiguous vs global select-by-colour
  // Pixel grid overlay at high zoom (persisted preference).
  const [pixelGrid,    setPixelGrid]   = useState(() => localStorage.getItem('kubuno:paintsharp:pixelGrid') !== '0')
  // Crop tool: the pending crop rectangle in doc space (null = not started).
  const [cropRect,     setCropRect]    = useState<{x:number;y:number;w:number;h:number}|null>(null)
  // Document dimensions mirror (docSize.current) so the status bar tracks crops/rotations.
  const [docDims,      setDocDims]     = useState<{w:number;h:number}|null>(null)
  // Parametric filter dialog (floating window with sliders + live preview).
  const [filterDialog, setFilterDialog] = useState<{ def: FilterDef; values: Record<string, number>; preview: boolean } | null>(null)
  const filterDialogRef = useRef(filterDialog); filterDialogRef.current = filterDialog
  // Space bar held → temporary hand tool (Photoshop-style).
  const [spacePan,     setSpacePan]    = useState(false)
  // Detected input device + its live pressure (pen = stylus/Apple Pencil, touch = finger).
  const [inputKind,    setInputKind]   = useState<'pen'|'touch'|'mouse'|null>(null)
  const [inputPressure,setInputPressure] = useState(0)   // current live pressure 0..1
  // Photoshop-style docks: the bottom panel group switches between tabs, and the
  // whole right dock can be hidden (Tab-to-hide) for a full-width canvas.
  const [panelsHidden, setPanelsHidden] = useState(false)
  const dockApi = useRef<DockController | null>(null)   // imperative handle to <DockArea>
  // Dock layout state, drag logic and persistence now live in <DockArea> (ui/Dock.tsx).
  // Mask editing: when on, the brush paints onto the active layer's mask (grayscale)
  // instead of its pixels. Brush hides (black), eraser reveals (white).
  const [editingMask, setEditingMask] = useState(false)
  const maskStroke = useRef<{ maskId: string; hide: boolean } | null>(null)
  const maskBase   = useRef<Uint8Array | null>(null)

  // ── Adjustments / Filters (non-destructive preview on active layer) ─────────
  const [adjust,      setAdjust]      = useState<Adjust>(ADJUST_ZERO)
  const [adjInvert,   setAdjInvert]   = useState(false)
  const [adjGray,     setAdjGray]     = useState(false)
  // Original pixels snapshot for the layer currently being adjusted.
  const adjBaseRef    = useRef<{ id: string; px: Uint8Array } | null>(null)
  // Filters (blur / sharpen / noise) - same non-destructive preview model.
  const [filter,      setFilter]      = useState<Filter>(FILTER_ZERO)
  const filtBaseRef   = useRef<{ id: string; px: Uint8Array } | null>(null)

  // ── Canvas / WebGL refs ───────────────────────────────────────────────────
  const canvasRef   = useRef<HTMLCanvasElement>(null)
  const overlayRef  = useRef<HTMLCanvasElement>(null)
  const viewportRef = useRef<HTMLDivElement>(null)
  const glRef       = useRef<WebGL2RenderingContext | null>(null)
  const progComp    = useRef<WebGLProgram | null>(null)
  const progAdj     = useRef<WebGLProgram | null>(null)
  const progDisp    = useRef<WebGLProgram | null>(null)
  const quadVAO     = useRef<WebGLVertexArrayObject | null>(null)
  const textures    = useRef<Map<string, WebGLTexture>>(new Map())
  // Layer-array reference for which textures were last ensured (skips the tree walk).
  const texEnsuredRef = useRef<LayerStructureItem[] | null>(null)
  const fbPair      = useRef<[ReturnType<typeof glFB>, ReturnType<typeof glFB>] | null>(null)
  // Pool of doc-size FB pairs for isolated group compositing (depth-bounded → frugal).
  const fbPoolAll   = useRef<ReturnType<typeof glFB>[]>([])
  const fbPoolFree  = useRef<ReturnType<typeof glFB>[]>([])
  const docSize     = useRef({ w: 1920, h: 1080 })
  const lastSrc     = useRef(0)
  const displayRaf  = useRef<number | null>(null)   // coalesces view-only redraws
  // Lazy mip rebuild bookkeeping (mips are only read below 25% zoom).
  const compositeVersion = useRef(0)   // bumped by every renderComposite
  const mipVersion       = useRef(-1)  // compositeVersion at last generateMipmap
  const mipSrc           = useRef(-1)  // which ping-pong texture the mips belong to
  const mipBuiltAt       = useRef(0)
  // While a stroke is being extended, compositing is scissored to the region
  // touched this frame (everything outside is still valid from the previous
  // frame, because the pass chain has the exact same shape for the whole stroke).
  const compositeScissor = useRef<{ x0: number; y0: number; x1: number; y1: number } | null>(null)
  const strokeFlushes    = useRef(0)   // frames flushed since stroke start

  // Stroke preview: offscreen Canvas 2D + WebGL texture (painted in doc space)
  const strokeCanvasRef  = useRef<HTMLCanvasElement | null>(null)
  const strokeTexRef     = useRef<WebGLTexture | null>(null)
  // null = no stroke in progress; set = show stroke at this layer position
  const strokePreviewRef = useRef<{ layerId: string; isErase: boolean } | null>(null)

  // Refs to avoid stale closures in event handlers
  const vsRef    = useRef(viewState)
  const rotRef   = useRef(viewRot)              // canvas rotation (radians)
  const viewSizeRef = useRef({ w: 1, h: 1 })    // viewport CSS size, kept in sync by render
  const layersRef= useRef(layers)
  const activeRef= useRef(activeId)
  const toolRef  = useRef(tool)
  const toolIdRef= useRef(toolId)
  /** True while a registered handler owns the in-flight gesture. */
  const toolGesture = useRef(false)
  const bsRef    = useRef(brushSize)
  const bhRef    = useRef(brushHard)
  const boRef    = useRef(brushOpac)
  const fgRef    = useRef(fgColor)
  const brushRef = useRef<BrushPreset>(DEFAULT_BRUSH)
  // The live brush = preset identity + edited hardness + edited dynamics. Merging
  // here (rather than reading the raw preset) is what makes the Brush Studio's
  // sliders - including hardness - actually affect painting.
  useEffect(() => {
    const preset = BRUSH_PRESETS.find(b => b.id === brushPreset) ?? DEFAULT_BRUSH
    brushRef.current = { ...preset, hardness: brushHard, ...brushDyn }
  }, [brushPreset, brushHard, brushDyn])
  useEffect(() => { vsRef.current     = viewState },  [viewState])
  useEffect(() => { rotRef.current     = viewRot },   [viewRot])
  useEffect(() => { layersRef.current = layers },     [layers])
  useEffect(() => { activeRef.current = activeId },   [activeId])
  useEffect(() => { toolRef.current   = tool },       [tool])
  // Leaving a tool aborts whatever gesture it had in flight (an open pen path, a
  // half-drawn polygonal lasso…), so nothing lingers behind the new tool.
  useEffect(() => {
    const previous = toolIdRef.current
    if (previous !== toolId) {
      const h = getTool(previous)
      if (h?.onCancel) h.onCancel(makeToolCtx())
      toolGesture.current = false
      toolPreview.current = null
    }
    toolIdRef.current = toolId
  }, [toolId]) // eslint-disable-line react-hooks/exhaustive-deps
  // Leaving the text tool commits any open text box.
  useEffect(() => { if (tool !== 'text' && textEdit) commitText() }, [tool]) // eslint-disable-line react-hooks/exhaustive-deps
  // Enter free-transform when the tool is selected; commit when leaving it.
  useEffect(() => {
    if (tool === 'transform') { if (!xfActive.current) enterTransform() }
    else if (xfActive.current) commitTransform()
  }, [tool]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { bsRef.current     = brushSize },  [brushSize])
  useEffect(() => { bhRef.current     = brushHard },  [brushHard])
  useEffect(() => { boRef.current     = brushOpac },  [brushOpac])
  useEffect(() => { fgRef.current     = fgColor },    [fgColor])
  // Focus the text box as soon as it opens.
  useEffect(() => {
    if (textEdit && textBoxRef.current) {
      const el = textBoxRef.current
      el.textContent = ''
      el.focus()
    }
  }, [textEdit])
  const pressureSensRef = useRef(pressureSens)
  useEffect(() => { pressureSensRef.current = pressureSens }, [pressureSens])
  const stabilizerRef = useRef(stabilizer)
  useEffect(() => { stabilizerRef.current = stabilizer }, [stabilizer])
  const brushFlowRef = useRef(brushFlow)
  useEffect(() => { brushFlowRef.current = brushFlow }, [brushFlow])
  const wandTolRef = useRef(wandTol)
  useEffect(() => { wandTolRef.current = wandTol }, [wandTol])
  const wandContigRef = useRef(wandContig)
  useEffect(() => { wandContigRef.current = wandContig }, [wandContig])
  const pixelGridRef = useRef(pixelGrid)
  useEffect(() => {
    pixelGridRef.current = pixelGrid
    try { localStorage.setItem('kubuno:paintsharp:pixelGrid', pixelGrid ? '1' : '0') } catch { /* ignore */ }
    redrawOverlay()
  }, [pixelGrid]) // eslint-disable-line react-hooks/exhaustive-deps
  const cropRectRef = useRef(cropRect)
  useEffect(() => { cropRectRef.current = cropRect; redrawOverlay() }, [cropRect]) // eslint-disable-line react-hooks/exhaustive-deps
  const spaceHeld = useRef(false)
  // Smoothed brush position (the lagging end of the stabilizer "string") and the
  // last raw cursor position, both in doc space. rawPt drives the end-of-stroke
  // catch-up so the line always reaches where the user lifted.
  const smoothPt = useRef<{x:number;y:number}|null>(null)
  const rawPt    = useRef<{x:number;y:number}|null>(null)
  const undoStack = useRef<UndoEntry[]>([])
  const redoStack = useRef<UndoEntry[]>([])
  const UNDO_MAX_ENTRIES = 60
  const UNDO_MAX_BYTES   = 384 * 1024 * 1024

  // Internal clipboard (copy/cut/paste as new layer) - doc-size RGBA.
  const clipboardRef = useRef<{ w: number; h: number; px: Uint8Array } | null>(null)
  // Last dropped selection (for "Reselect").
  const lastSelMask  = useRef<Uint8Array | null>(null)
  // Marching-ants outline: doc-space Path2D rebuilt when the mask changes, plus
  // the animation phase advanced by a timer while a selection is active.
  const selPathRef   = useRef<Path2D | null>(null)
  const antsPhase    = useRef(0)
  // Crop tool drag state.
  const cropDrag     = useRef<null | { mode: 'new' | 'move' | 'nw' | 'ne' | 'se' | 'sw'; sx: number; sy: number; start: {x:number;y:number;w:number;h:number} }>(null)
  // Per-layer texture version + PNG encode cache: autosave re-encodes only the
  // layers whose pixels actually changed since the previous save.
  const texVersion   = useRef<Map<string, number>>(new Map())
  const pngCache     = useRef<Map<string, { v: number; png: string }>>(new Map())
  // Arrow-key nudge: coalesce a burst of presses into a single undo entry.
  const nudgeTimer   = useRef<ReturnType<typeof setTimeout> | null>(null)

  // Drawing state
  const isDrawing  = useRef(false)
  const dragPan    = useRef<{sx:number;sy:number;px:number;py:number}|null>(null)
  const selStart   = useRef<{x:number;y:number}|null>(null)
  // Pixel selection: 0=outside, 255=inside (null = no selection → whole layer editable)
  const selMask    = useRef<Uint8Array|null>(null)
  const selCanvas  = useRef<HTMLCanvasElement|null>(null) // cached doc-res tint for the overlay
  const lassoPts   = useRef<{x:number;y:number}[]|null>(null)
  // Free transform of the active layer (move / scale / rotate)
  const xfActive = useRef(false)
  const xfSnap   = useRef<Uint8Array|null>(null)
  const xf       = useRef({ tx:0, ty:0, scale:1, rot:0 })
  const xfDrag   = useRef<null | { mode:'move'|'scale'|'rotate'; downX:number; downY:number; start:{tx:number;ty:number;scale:number;rot:number}; startDist:number; startAng:number }>(null)
  // Rotate-tool drag: pointer angle (rad) about viewport centre at grab + rot then.
  const dragRot    = useRef<{startAngle:number;startRot:number}|null>(null)
  // Zoom-tool scrubby drag: anchor + start zoom; right/up = in, left/down = out.
  const zoomDrag   = useRef<{x0:number;y0:number;startZoom:number;button:number;moved:boolean}|null>(null)
  // Two-finger gesture: every active touch pointer + the transform snapshot at grab.
  const touchPts   = useRef<Map<number,{x:number;y:number}>>(new Map())
  const gesture    = useRef<{
    startDist:number; startAngle:number; startZoom:number; startRot:number;
    docMidX:number; docMidY:number;
  }|null>(null)

  // Brush stroke doc-space points (p = effective pressure 0..1)
  const strokeDocPts = useRef<{x:number;y:number;p:number}[]>([])

  // Incremental stroke-render state (persists across pointermove so we stamp only
  // the dabs for newly-added points instead of redrawing the whole stroke).
  const dabCarry   = useRef(0)               // leftover arc-length since last dab
  const dabSeed    = useRef(0x2545f491)      // PRNG state (continuous across stamps)
  const lastDabIdx = useRef(-1)              // index of the last point already stamped
  // Union of the canvas region touched since the last GPU upload (doc-space px).
  const strokeDirty = useRef<{x0:number;y0:number;x1:number;y1:number}|null>(null)
  const strokeBBox  = useRef<{x0:number;y0:number;x1:number;y1:number}|null>(null)
  const strokeRaf   = useRef<number | null>(null)

  // Save mutation
  const saveMut = useMutation({
    mutationFn: (ls: LayerStructureItem[]) => layerApi.saveStructure(docId!, ls),
  })

  // ── WebGL init (runs once on mount) ──────────────────────────────────────
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const gl = canvas.getContext('webgl2', { premultipliedAlpha: false, alpha: true, preserveDrawingBuffer: true })
    if (!gl) { setWebglError(t('layer_webgl_unsupported')); return }
    glRef.current = gl
    try {
      progComp.current = glProg(gl, VERT_COMP, FRAG_COMPOSITE)
      progAdj.current  = glProg(gl, VERT_COMP, FRAG_ADJUST)
      progDisp.current = glProg(gl, VERT_DISP, FRAG_DISPLAY)
      quadVAO.current  = glVAO(gl, progDisp.current)
    } catch(e) { setWebglError(String(e)); return }
    const { w, h } = docSize.current
    fbPair.current = [glFB(gl, w, h), glFB(gl, w, h)]
  }, [])

  // ── Init layers + centering when doc loads ────────────────────────────────
  useEffect(() => {
    if (!doc && !embedded) return
    const W = embedded ? embed!.width : doc!.width
    const H = embedded ? embed!.height : doc!.height
    docSize.current = { w: W, h: H }
    setDocDims({ w: W, h: H })

    const lsRaw = embedded ? [] : ((doc!.layers_structure as LayerStructureItem[]) ?? [])
    // Metadata kept in state (without the pixels); the pixels live in a texture.
    const stripData = (nodes: LayerStructureItem[]): LayerStructureItem[] =>
      nodes.map(({ data: _d, mask_data: _m, children, ...meta }) =>
        children ? { ...meta, children: stripData(children) } : { ...meta })
    const initial: LayerStructureItem[] = lsRaw.length > 0 ? stripData(lsRaw) : [{
      id: newId(), type: 'raster', name: 'Fond',
      visible: true, locked: false, opacity: 100, blendMode: 'normal',
      x: 0, y: 0, mask: null, effects: [],
    }]
    setLayers(initial)
    setActiveId(initial[0].id)

    // Recreate FB pair at correct doc size
    const gl = glRef.current
    if (gl) {
      fbPair.current = [glFB(gl, W, H), glFB(gl, W, H)]
      // Discard the group-isolation pool (stale size); it refills lazily.
      fbPoolAll.current.forEach(f => { gl.deleteFramebuffer(f.fb); gl.deleteTexture(f.tex) })
      fbPoolAll.current = []; fbPoolFree.current = []
      if (embedded) {
        // Single transparent cel layer seeded with the incoming PNG (if any).
        const fond = initial[0]
        if (!textures.current.has(fond.id)) createTex(gl, fond.id, W, H)
        if (embed!.initial) loadPngToTex(fond.id, embed!.initial)
      } else {
        // Ensure textures + restore the pixels from the file (.kblay).
        const src = lsRaw.length > 0 ? lsRaw : initial
        leaves(src).forEach(l => {
          if (l.type !== 'raster') return
          if (!textures.current.has(l.id)) createTex(gl, l.id, W, H, l.name === 'Fond')
          const at = (l.x != null && l.y != null) ? { x: l.x, y: l.y } : undefined
          if (l.data) loadPngToTex(l.id, l.data, at)
          if (l.mask?.enabled && l.mask_data) {
            if (!textures.current.has(maskKey(l.id))) createTex(gl, maskKey(l.id), W, H, true)
            loadPngToTex(maskKey(l.id), l.mask_data, at)
          }
        })
      }
    }

    // Center canvas after layout
    setTimeout(() => {
      const vp = viewportRef.current
      if (!vp) return
      const { width, height } = vp.getBoundingClientRect()
      if (width === 0 || height === 0) return
      const zoom = Math.max(0.05, Math.min(1.5,
        Math.min((width - 60) / W, (height - 60) / H)
      ))
      setViewState({
        zoom,
        panX: (width  - W * zoom) / 2,
        panY: (height - H * zoom) / 2,
      })
    }, 0)
  }, [doc, embedded]) // eslint-disable-line react-hooks/exhaustive-deps

  // Re-composite the whole layer tree only when the layers themselves change.
  useEffect(() => {
    renderComposite()
    redrawOverlay()
  }, [layers]) // eslint-disable-line react-hooks/exhaustive-deps

  // View-only changes (pan / zoom / rotation) never touch the pixels, so they
  // skip the expensive tree compositing and just re-blit the last composite -
  // coalesced to one redraw per frame (see scheduleDisplay).
  useEffect(() => {
    scheduleDisplay() // re-blit + overlay, aligned with pan/zoom/rotation
  }, [viewState, viewRot]) // eslint-disable-line react-hooks/exhaustive-deps

  // Structural changes (load, add/delete/reorder…) refresh thumbnails. Keyed on
  // `layers` ONLY - never viewState - so panning/zooming triggers no readbacks.
  useEffect(() => { setThumbNonce(v => v + 1) }, [layers])

  // Sync overlay size
  useEffect(() => {
    const ov = overlayRef.current
    if (!ov) return
    // The backing store must follow the device pixel ratio, exactly like the WebGL
    // canvas does. Sizing it in CSS pixels made the browser upscale the whole
    // overlay - cursor, marching ants, crop frame and guides all came out soft.
    // Drawing code keeps working in CSS pixels: `overlayCtx()` applies the scale.
    const sync = () => {
      const dpr = window.devicePixelRatio || 1
      const w = Math.max(1, Math.round(ov.offsetWidth * dpr))
      const h = Math.max(1, Math.round(ov.offsetHeight * dpr))
      if (ov.width !== w || ov.height !== h) { ov.width = w; ov.height = h }
    }
    const ro = new ResizeObserver(sync)
    ro.observe(ov)
    sync()
    const onDpr = () => { sync(); repaintOverlay() }
    window.addEventListener('resize', onDpr)
    return () => { ro.disconnect(); window.removeEventListener('resize', onDpr) }
  }, [])

  // Global pointer listeners for pan (works for mouse AND stylus, survives canvas exit)
  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const pan = dragPan.current
      if (!pan) return
      setViewState(prev => ({
        ...prev,
        panX: pan.px + (e.clientX - pan.sx),
        panY: pan.py + (e.clientY - pan.sy),
      }))
    }
    const onUp = () => { dragPan.current = null }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    return () => { window.removeEventListener('pointermove', onMove); window.removeEventListener('pointerup', onUp) }
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // Autosave (debounced, with a flush on unmount/close).
  // Triggered by both structure changes (`layers`) and pixel changes
  // (`thumbNonce`, bumped on every writeTex). Serialises the pixels.
  useDebouncedAutosave(
    { s: layers, p: thumbNonce },
    (embedded || !!docId) && layers.length > 0,
    () => { if (embedded) embed!.onCommit(compositeToPng()); else saveMut.mutate(buildSaveStructure()) },
  )

  // ── Adjustments / Filters ──────────────────────────────────────────────────
  const activeLayer = findInTree(layers, activeId)
  // Status-bar zoom presets menu (MenuDropdown via the shared context-menu hook).
  const zoomMenu = useContextMenu()
  // Leaving mask editing if the active layer has no mask.
  useEffect(() => { if (!activeLayer?.mask?.enabled && editingMask) setEditingMask(false) }, [activeId, activeLayer?.mask?.enabled]) // eslint-disable-line react-hooks/exhaustive-deps
  const adjustDirty = !adjustIsZero(adjust) || adjInvert || adjGray

  // Live preview (debounced) whenever adjustment values change.
  useEffect(() => {
    const id = activeRef.current
    if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked) return
    if (!adjustDirty) {
      // restore base if we had one
      const base = adjBaseRef.current
      if (base && base.id === id) {
        const px = new Uint8Array(base.px.length); px.set(base.px)
        writeTex(id, px)
        adjBaseRef.current = null
      }
      return
    }
    const handle = setTimeout(() => {
      const base = ensureAdjBase()
      if (!base) return
      const out = applyAdjustments(base, adjust, adjInvert, adjGray)
      writeTex(id, out)
    }, 30)
    return () => clearTimeout(handle)
  }, [adjust, adjInvert, adjGray]) // eslint-disable-line react-hooks/exhaustive-deps

  // When the active layer changes, drop any pending preview (restore base).
  useEffect(() => {
    const base = adjBaseRef.current
    if (base && base.id !== activeId) {
      const px = new Uint8Array(base.px.length); px.set(base.px)
      writeTex(base.id, px)
      adjBaseRef.current = null
    }
    setAdjust(ADJUST_ZERO); setAdjInvert(false); setAdjGray(false)
  }, [activeId]) // eslint-disable-line react-hooks/exhaustive-deps

  // ── Filters: preview / apply / reset (mirror of adjustments) ────────────────
  const filterDirty = !filterIsZero(filter)

  // ── Parametric filter dialog (floating window, live preview) ──────────────────
  // `filterDialogBase` holds the untouched layer pixels captured on open; every
  // preview and the final apply run the filter against this base, so dragging a
  // slider never compounds. Cancel restores the base; OK commits with undo.
  const filterDialogBase = useRef<{ id: string; px: Uint8Array } | null>(null)
  const filterPreviewRaf = useRef<number | null>(null)

  // Kick off the first on-canvas preview when a filter dialog opens.
  useEffect(() => {
    if (filterDialog) previewFilter(filterDialog.values, filterDialog.preview)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filterDialog?.def.id])
  useEffect(() => {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked) return
    if (!filterDirty) {
      const base = filtBaseRef.current
      if (base && base.id === id) { const px = new Uint8Array(base.px.length); px.set(base.px); writeTex(id, px); filtBaseRef.current = null }
      return
    }
    const handle = setTimeout(() => {
      const base = ensureFiltBase(); if (!base) return
      const { w, h } = docSize.current
      writeTex(id, applyFilters(base, w, h, filter))
    }, 60)
    return () => clearTimeout(handle)
  }, [filter]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const base = filtBaseRef.current
    if (base && base.id !== activeId) { const px = new Uint8Array(base.px.length); px.set(base.px); writeTex(base.id, px); filtBaseRef.current = null }
    setFilter(FILTER_ZERO)
  }, [activeId])

  // ── Selections (rectangle · ellipse · lasso · magic wand) ───────────────────
  // Boolean combine mode captured at pointer-down (Shift = add, Alt = subtract,
  // Shift+Alt = intersect), applied when the new shape commits.
  const selModeRef = useRef<'replace' | 'add' | 'sub' | 'intersect'>('replace')

  // Marching-ants animation: advance the dash phase on a light timer while a
  // selection is active (nothing runs when there is no selection).
  useEffect(() => {
    if (!hasSel) return
    const iv = setInterval(() => {
      antsPhase.current = (antsPhase.current + 1) % 8
      if (!isDrawing.current) redrawOverlay()
    }, 120)
    return () => clearInterval(iv)
  }, [hasSel])

  // ── Tool handler plumbing ─────────────────────────────────────────────────
  /** Live overlay preview owned by the active tool, if any. */
  const toolPreview = useRef<((ctx: CanvasRenderingContext2D) => void) | null>(null)
  const [toolStatus, setToolStatus] = useState<string | null>(null)

  /** Tools the rail must grey out: no legacy behaviour AND no registered handler. */
  const unimplementedTools = (() => {
    const live = new Set<ToolId>([...registeredTools()])
    for (const id of ALL_TOOL_IDS) if (legacyForTool(id)) live.add(id)
    return ALL_TOOL_IDS.filter(id => !live.has(id))
  })()

  /** Last pointer position, so the overlay can be repainted without a move event. */
  const cursorPt = useRef<{ x: number; y: number } | null>(null)

  // Multi-entry dab-sprite cache, keyed by quantized (radius, hardness, color). A
  // stylus varies the radius on every sample, so a single-entry cache would rebuild
  // the radial gradient for every dab - the Map keeps one sprite per radius bucket
  // and `drawImage` scales it to the exact size, so size variation stays smooth.
  const dabSpriteCache = useRef<Map<string, HTMLCanvasElement>>(new Map())

  // ── Input devices (mouse · finger · pen/Apple Pencil) ───────────────────────
  const penEverRef   = useRef(false)              // a real stylus has been seen this session
  const activePtrId  = useRef<number | null>(null) // the single pointer currently drawing
  // Velocity tracking to synthesise pressure for devices without it (finger/mouse).
  const velPrev      = useRef<{ x: number; y: number; t: number } | null>(null)
  const penTiltRef   = useRef(0)
  const inputPressureRef = useRef(0.65)

  // Update the on-screen device indicator. The kind change is rare (commit
  // immediately) but the pressure % is a cosmetic readout, so it is throttled to
  // ~8 Hz: a React setState on every pointermove re-renders the whole editor and
  // was a measurable drag while painting. `force` (pointer up/down) flushes it.
  const lastPressurePush = useRef(0)
  const inputKindRef = useRef<'pen'|'touch'|'mouse'|null>(null)

  // Wheel: Ctrl/⌘+scroll zooms about the cursor (also what trackpad pinch sends),
  // plain scroll pans. Attached natively with { passive: false } - React's
  // delegated wheel listener can be passive, in which case preventDefault() is
  // ignored and Ctrl+wheel would zoom the whole browser page instead.
  useEffect(() => {
    const cv = canvasRef.current
    if (!cv) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const rect = cv.getBoundingClientRect()
      const mx = e.clientX - rect.left, my = e.clientY - rect.top
      if (e.ctrlKey || e.metaKey) {
        zoomAtPoint(mx, my, e.deltaY < 0 ? 1.12 : 0.9)
      } else {
        setViewState(prev => ({ ...prev, panX: prev.panX - e.deltaX, panY: prev.panY - e.deltaY }))
      }
    }
    cv.addEventListener('wheel', onWheel, { passive: false })
    return () => cv.removeEventListener('wheel', onWheel)
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // ── Keyboard shortcuts ────────────────────────────────────────────────────
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement
          || (e.target instanceof HTMLElement && e.target.isContentEditable)) return
      const mod = e.ctrlKey || e.metaKey
      const k = e.key.toLowerCase()

      // Space → temporary hand tool (hold to pan with any tool active).
      if (e.key === ' ' && !mod) {
        if (!spaceHeld.current) { spaceHeld.current = true; setSpacePan(true) }
        e.preventDefault()
        return
      }

      // Layer-management combos take priority over single-key tool switches.
      if (mod && !e.shiftKey && k === 'e') { e.preventDefault(); if (activeRef.current) mergeDown(activeRef.current); return }
      if (mod &&  e.shiftKey && k === 'e') { e.preventDefault(); flattenImage(); return }
      if (mod && !e.shiftKey && k === 'g') { e.preventDefault(); if (activeRef.current) groupLayer(activeRef.current); return }
      if (mod &&  e.shiftKey && k === 'g') { e.preventDefault(); if (activeRef.current) ungroupLayer(activeRef.current); return }

      // Clipboard & layer-via-copy.
      if (mod && !e.shiftKey && k === 'c') { e.preventDefault(); copySelection(false); return }
      if (mod && !e.shiftKey && k === 'x') { e.preventDefault(); copySelection(true); return }
      if (mod && !e.shiftKey && k === 'v') { e.preventDefault(); pasteAsLayer(); return }
      if (mod && !e.shiftKey && k === 'j') { e.preventDefault(); layerViaCopy(); return }

      // Selection management.
      if (mod && !e.shiftKey && k === 'a') { e.preventDefault(); selectAll(); return }
      if (mod &&  e.shiftKey && k === 'i') { e.preventDefault(); invertSelection(); return }
      if (mod &&  e.shiftKey && k === 'd') { e.preventDefault(); reselect(); return }
      if (mod && !e.shiftKey && k === 'd') { e.preventDefault(); deselect(); return }

      // Fill foreground (Alt+Backspace) - Photoshop muscle memory.
      if (e.altKey && e.key === 'Backspace') { e.preventDefault(); fillSelection(false); return }

      // Delete: clear the selection content when one is active, else delete the layer.
      if (e.key === 'Delete' && !mod && !xfActive.current && activeRef.current) {
        e.preventDefault()
        if (selMask.current) fillSelection(true)
        else deleteLayer(activeRef.current)
        return
      }

      // Arrow keys nudge the active layer (Shift = 10 px).
      if (!mod && (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
        const step = e.shiftKey ? 10 : 1
        const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0
        const dy = e.key === 'ArrowUp'   ? -step : e.key === 'ArrowDown'  ? step : 0
        e.preventDefault(); nudgeLayer(dx, dy)
        return
      }

      // Brush size [ ] and hardness { } (Photoshop-style).
      if (!mod && e.key === '[') { sizeTouched.current = true; setBrushSize(v => Math.max(1,   v - (v > 50 ? 10 : v > 10 ? 5 : 1))); return }
      if (!mod && e.key === ']') { sizeTouched.current = true; setBrushSize(v => Math.min(500, v + (v >= 50 ? 10 : v >= 10 ? 5 : 1))); return }
      if (!mod && e.key === '{') { setBrushHard(v => Math.max(0,   v - 10)); return }
      if (!mod && e.key === '}') { setBrushHard(v => Math.min(100, v + 10)); return }

      // A registered handler gets first refusal on Enter / Escape so a path or a
      // polygonal lasso can commit or abort without the legacy branches firing.
      {
        const h = getTool(toolIdRef.current)
        if (h && (e.key === 'Enter' || e.key === 'Escape')) {
          const fn = e.key === 'Enter' ? h.onCommit : h.onCancel
          if (fn) { e.preventDefault(); fn(makeToolCtx()); return }
        }
      }

      // Crop tool: Enter applies, Escape cancels.
      if (e.key === 'Enter'  && toolRef.current === 'crop' && cropRectRef.current) { e.preventDefault(); applyCrop(); return }
      if (e.key === 'Escape' && toolRef.current === 'crop' && cropRectRef.current) { e.preventDefault(); setCropRect(null); return }

      // Free transform is a COMMAND, not a tool (Ctrl+T, like Photoshop). `T`
      // itself now belongs to the type family, so the two no longer collide.
      if (mod && k === 't') { e.preventDefault(); setTool('transform'); return }

      // Single-key tool switches, resolved against the family table so that
      // Shift+<key> cycles inside a family exactly as the rail's flyout does.
      if (!mod && !e.altKey) {
        if (e.key === 'R') { rotRef.current = 0; setViewRot(0); return } // Shift+R resets rotation
        // Colour swatches: X swaps, D restores black/white (Photoshop bindings).
        if (k === 'x') { e.preventDefault(); swapColors();  return }
        if (k === 'd') { e.preventDefault(); resetColors(); return }
        const next = toolForKeystroke(k, { shift: e.shiftKey, current: toolForLegacy(toolRef.current) })
        if (next) {
          const legacy = legacyForTool(next)
          // Silently ignore keys that resolve to a family we cannot drive yet,
          // rather than dropping the user on an inert tool.
          if (legacy) { e.preventDefault(); setTool(legacy); return }
        }
      }

      if (e.key === 'Enter' && xfActive.current)  { e.preventDefault(); commitTransform() }
      if (e.key === 'Escape' && xfActive.current) { e.preventDefault(); cancelTransform() }
      // Compare against the lowercased key: with Shift held `e.key` is 'Z', so
      // testing for 'z' meant Ctrl+Shift+Z never reached redo at all.
      if (mod && !e.shiftKey && k === 'z') { e.preventDefault(); undo() }
      if (mod && (e.shiftKey && k === 'z' || k === 'y')) { e.preventDefault(); redo() }
      if (mod && e.key==='0') {
        e.preventDefault()
        const vp = viewportRef.current
        if (!vp) return
        const { width, height } = vp.getBoundingClientRect()
        const { w, h } = docSize.current
        const zoom = Math.max(0.05, Math.min(1.5, Math.min((width-60)/w,(height-60)/h)))
        setViewState({ zoom, panX:(width-w*zoom)/2, panY:(height-h*zoom)/2 })
        rotRef.current = 0; setViewRot(0) // fit also straightens the canvas
      }
      if (mod && e.key==='1') {
        // 100% zoom centred on the viewport (actual pixels).
        e.preventDefault()
        setZoomAt(viewSizeRef.current.w / 2, viewSizeRef.current.h / 2, 1)
      }
      if (mod && (e.key==='=' || e.key==='+')) {
        e.preventDefault()
        setViewState(prev => {
          const nz = Math.min(20, prev.zoom * 1.2)
          const vp = viewportRef.current
          if (!vp) return { ...prev, zoom: nz }
          const { width, height } = vp.getBoundingClientRect()
          return { zoom: nz, panX: width/2-(width/2-prev.panX)*(nz/prev.zoom), panY: height/2-(height/2-prev.panY)*(nz/prev.zoom) }
        })
      }
      if (mod && e.key==='-') {
        e.preventDefault()
        setViewState(prev => {
          const nz = Math.max(0.02, prev.zoom * 0.8)
          const vp = viewportRef.current
          if (!vp) return { ...prev, zoom: nz }
          const { width, height } = vp.getBoundingClientRect()
          return { zoom: nz, panX: width/2-(width/2-prev.panX)*(nz/prev.zoom), panY: height/2-(height/2-prev.panY)*(nz/prev.zoom) }
        })
      }
    }
    const hUp = (e: KeyboardEvent) => {
      if (e.key === ' ') { spaceHeld.current = false; setSpacePan(false) }
    }
    window.addEventListener('keydown', h)
    window.addEventListener('keyup', hUp)
    return () => { window.removeEventListener('keydown', h); window.removeEventListener('keyup', hUp) }
  }, [])

  // Isolate a layer: hide everything except it and its ancestors. Clicking the same
  // layer's solo again restores the previous visibility of every node.
  const soloMemory = useRef<{ map: Map<string, boolean>; id: string } | null>(null)

  // ── Editor logic ──────────────────────────────────────────────────────────
  // The functions below live in editor/*.ts. They are rebuilt on every render
  // from the current state (same closure semantics as when they were declared
  // inline) and reach each other through `F`.
  const S: EditorState = {
    UNDO_MAX_BYTES, UNDO_MAX_ENTRIES, activePtrId, activeRef, adjBaseRef, adjGray, adjInvert, adjust,
    adjustDirty, antsPhase, bgColor, boRef, brushFlow, brushFlowRef, brushHard, brushOpac, brushRef, bsRef,
    canvasRef, clipboardRef, compositeScissor, compositeVersion, cropDrag, cropRectRef, cursorPt, dabCarry,
    dabSeed, dabSpriteCache, displayRaf, doc, docId, docSize, dragPan, dragRot, editingMask, embedded, fbPair,
    fbPoolAll, fbPoolFree, fgRef, filtBaseRef, filter, filterDialogBase, filterDialogRef, filterDirty,
    filterPreviewRaf, fontFamily, fontSize, gesture, glRef, inputKindRef, inputPressureRef, isDrawing,
    lassoPts, lastDabIdx, lastPressurePush, lastSelMask, lastSrc, layersRef, maskBase, maskStroke, mipBuiltAt,
    mipSrc, mipVersion, nudgeTimer, overlayRef, penEverRef, penTiltRef, pixelGridRef, pngCache,
    pressureSensRef, progAdj, progComp, progDisp, pushColorHistory, quadVAO, rawPt, redoStack, rotRef, saveMut,
    selCanvas, selMask, selModeRef, selPathRef, selStart, selection, setActiveId, setAdjGray, setAdjInvert,
    setAdjust, setBrushDyn, setBrushFlow, setBrushHard, setBrushPreset, setBrushSize, setCropRect, setDocDims,
    setEditingMask, setFgColor, setFilter, setFilterDialog, setHasSel, setInputKind, setInputPressure,
    setLayers, setRedoCount, setSelection, setTextEdit, setTextValue, setThumbNonce, setTool, setToolStatus,
    setUndoCount, setViewRot, setViewState, sizeTouched, smoothPt, soloMemory, spaceHeld, stabilizerRef,
    strokeBBox, strokeCanvasRef, strokeDirty, strokeDocPts, strokeFlushes, strokePreviewRef, strokeRaf,
    strokeTexRef, t, texEnsuredRef, texVersion, textEdit, textValue, textures, toolGesture, toolIdRef,
    toolPreview, toolRef, touchPts, undoStack, velPrev, viewSizeRef, viewportRef, vsRef, wandContigRef,
    wandTolRef, xf, xfActive, xfDrag, xfSnap, zoomDrag,
  }
  const F = {} as EditorApi
  Object.assign(F, makeHistory(S, F), makeGlCore(S, F), makeAdjust(S, F), makeView(S, F), makeSelection(S, F), makeFreeTransform(S, F), makeToolBridge(S, F), makeStrokeTex(S, F), makeBrushInput(S, F), makePointer(S, F), makeLayerOps(S, F))
  const {
    createTex, writeTex, loadPngToTex, buildSaveStructure, maskKey, scheduleDisplay, renderComposite, undo,
    redo, ensureAdjBase, resetAdjust, applyAdjust, ensureFiltBase, resetFilter, applyFilter, openFilter,
    previewFilter, commitFilter, closeFilterDialog, screenToDoc, docToScreen, zoomAtPoint, setZoomAt, deselect,
    reselect, selectAll, invertSelection, selectFromAlpha, growSelection, shrinkSelection, featherSelection,
    fillSelection, redrawOverlay, enterTransform, commitTransform, cancelTransform, exportImage, exportPng,
    drawNavThumb, navCenter, fitToScreen, makeToolCtx, toolPointer, overlayCtx, repaintOverlay, clearCursor,
    commitText, onPointerDown, onPointerMove, onPointerUp, addLayer, addAdjustmentLayer, deleteLayer,
    updateLayer, duplicateLayer, groupLayer, ungroupLayer, toggleClip, setLayerColor, canMergeDown,
    compositeToPng, mergeDown, flattenImage, transformDocument, applyCrop, cropToSelection, transformLayer,
    nudgeLayer, copySelection, pasteAsLayer, layerViaCopy, importImageAsLayer, importImageFromPicker,
    soloLayer, reorderLayers, paintLayerThumb, addMask, removeMask, selectBrush, handleSetBrushSize,
  } = F

  const cursor =
    spacePan          ? 'grab'      :
    tool === 'hand'   ? 'grab'      :
    tool === 'zoom'   ? 'zoom-in'   :
    tool === 'crop'   ? 'crosshair' :
    tool === 'rotate' ? 'grab'      : 'none'

  if (!docId && !embedded) return null
  if (webglError) {
    return (
      <div className="h-full flex items-center justify-center" style={{ background: C.bg }}>
        <div className="text-center max-w-sm p-6">
          <Layers size={32} style={{ color: C.accent }} className="mx-auto mb-3" />
          <p className="text-sm" style={{ color: C.textDim }}>{webglError}</p>
        </div>
      </div>
    )
  }

  // Dock panel registry consumed by <DockArea> (label + body for each panel id).
  const dockPanels = {
    navigator: { label: t('layer_panel_navigator'), render: () => (
      <Navigator docW={docSize.current.w} docH={docSize.current.h} refresh={drawNavThumb}
        screenToDoc={(cx,cy)=>{
          // Live transform from render-scope state (vsRef lags one render).
          const { w, h } = viewSizeRef.current
          let bx=cx, by=cy
          if (viewRot) {
            const cvx=w/2, cvy=h/2, dx=cx-cvx, dy=cy-cvy
            const cs=Math.cos(-viewRot), sn=Math.sin(-viewRot)
            bx=cvx+(dx*cs-dy*sn); by=cvy+(dx*sn+dy*cs)
          }
          return [(bx-viewState.panX)/viewState.zoom, (by-viewState.panY)/viewState.zoom]
        }} onCenter={navCenter}
        zoom={viewState.zoom} onZoom={(z)=>setZoomAt(viewSizeRef.current.w/2, viewSizeRef.current.h/2, z)}
        viewW={viewSizeRef.current.w} viewH={viewSizeRef.current.h} C={C} />
    ) },
    layers: { label: t('layer_panel_layers'), render: () => (
      <LayersPanel t={t} bare
        layers={layers} activeId={activeId} editLayerId={editLayerId} editName={editName}
        onSelect={setActiveId}
        onToggleVisible={id => updateLayer(id, { visible: !findInTree(layers, id)?.visible })}
        onToggleLock={id => updateLayer(id, { locked: !findInTree(layers, id)?.locked })}
        onDelete={deleteLayer} onAdd={addLayer} onAddAdjustment={addAdjustmentLayer}
        onOpacity={(id,v) => updateLayer(id, { opacity: v })}
        onBlend={(id,v) => updateLayer(id, { blendMode: v })}
        onStartRename={(id, name) => { setEditLayerId(id); setEditName(name) }}
        onCommitRename={name => { if(editLayerId) updateLayer(editLayerId, { name }); setEditLayerId(null) }}
        onCancelRename={() => setEditLayerId(null)}
        editingMask={editingMask} onAddMask={addMask} onRemoveMask={removeMask}
        onToggleEditMask={() => setEditingMask(v => !v)}
        onDuplicate={duplicateLayer} onReorder={reorderLayers} paintThumb={paintLayerThumb} thumbVersion={thumbNonce}
        onFill={(id,v) => updateLayer(id, { fill: v })}
        onToggleLockAlpha={id => updateLayer(id, { lockAlpha: !findInTree(layers, id)?.lockAlpha })}
        onToggleLockPosition={id => updateLayer(id, { lockPosition: !findInTree(layers, id)?.lockPosition })}
        onGroup={groupLayer} onUngroup={ungroupLayer} onToggleClip={toggleClip}
        onMergeDown={mergeDown} canMergeDown={canMergeDown} onFlatten={flattenImage}
        onSolo={soloLayer} onSetColor={setLayerColor}
        onToggleExpand={id => updateLayer(id, { expanded: !findInTree(layers, id)?.expanded })} />
    ) },
    brush: { label: t('layer_tab_brush'), render: () => (
      <ToolProps t={t} bare tool={tool}
        brushSize={brushSize} setBrushSize={handleSetBrushSize} brushHard={brushHard} setBrushHard={setBrushHard}
        brushOpac={brushOpac} setBrushOpac={setBrushOpac} brushFlow={brushFlow} setBrushFlow={setBrushFlow}
        pressureSens={pressureSens} setPressureSens={setPressureSens}
        stabilizer={stabilizer} setStabilizer={setStabilizer} inputKind={inputKind} inputPressure={inputPressure}
        brushPreset={brushPreset} onSelectBrush={selectBrush} brushSelOpen={brushSelOpen} setBrushSelOpen={setBrushSelOpen} />
    ) },
    adjust: { label: t('layer_panel_adjust'), render: () => (
      <AdjustmentsPanel t={t} bare adjust={adjust} setAdjust={setAdjust} invert={adjInvert} setInvert={setAdjInvert}
        gray={adjGray} setGray={setAdjGray} dirty={adjustDirty} canEdit={!!activeLayer && !activeLayer.locked}
        onApply={applyAdjust} onReset={resetAdjust} />
    ) },
    filters: { label: t('layer_panel_filters'), render: () => (
      <FiltersPanel t={t} bare filter={filter} setFilter={setFilter} dirty={filterDirty}
        canEdit={!!activeLayer && !activeLayer.locked} onApply={applyFilter} onReset={resetFilter} />
    ) },
  }

  // Embedded inside another editor → bare shell (WorkspaceShell can't be nested).
  const Shell = (embedded ? EmbedShell : EditorShell) as typeof EditorShell

  return (
    <Shell theme={C}
      chromeless
      topbarHeight={64}
      onBack={embedded ? () => { embed!.onCommit(compositeToPng()); embed!.onClose() } : () => { if(docId&&layers.length>0) saveMut.mutate(buildSaveStructure()); navigate('/paintsharp/layer') }}
      title={embedded ? (embed!.title ?? 'Frame') : titleDraft}
      onTitleChange={embedded ? undefined : setTitleDraft}
      onTitleCommit={embedded ? undefined : commitTitle}
      titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
      subtitle="Layer" docInfo={docDims ? `${docDims.w}×${docDims.h}` : doc ? `${doc.width}×${doc.height}` : undefined}
      titleActions={embedded ? undefined : (
        <button
          onClick={() => starMut.mutate(!doc?.is_starred)}
          title={doc?.is_starred ? t('layer_unstar', { defaultValue: 'Retirer des favoris' }) : t('layer_star', { defaultValue: 'Ajouter aux favoris' })}
          className="p-1.5 rounded hover:bg-white/10 flex-shrink-0 transition-colors"
          style={{ color: doc?.is_starred ? '#f9ab00' : C.textDim }}>
          <Star size={15} fill={doc?.is_starred ? 'currentColor' : 'none'} />
        </button>
      )}
      onDelete={embedded ? undefined : () => trashMut.mutate()}
      deleteTitle={t('layer_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
      deleteConfirm={{
        title: t('layer_delete_confirm_title', { defaultValue: 'Supprimer ce document ?' }),
        message: t('layer_delete_confirm_msg', { defaultValue: 'Le document sera déplacé dans la corbeille.' }),
        confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
        variant: 'danger',
      }}
      topbarActions={<>
        <button onClick={() => setPanelsHidden(v => !v)} title={t('layer_toggle_tabs')}
                className="p-1.5 rounded hover:bg-white/10"
                style={{ color: panelsHidden ? C.accent : C.textDim, background: panelsHidden ? C.accent+'22' : 'transparent' }}>
          <PanelRight size={14} />
        </button>
        <div style={{ width:1, height:20, background:C.border }} />
        <button onClick={undo} disabled={undoCount===0} title={t('layer_undo_title')} className="p-1.5 rounded hover:bg-white/10 disabled:opacity-30"><Undo2 size={14} style={{ color:C.textDim }} /></button>
        <button onClick={redo} disabled={redoCount===0} title={t('layer_redo_title')} className="p-1.5 rounded hover:bg-white/10 disabled:opacity-30"><Redo2 size={14} style={{ color:C.textDim }} /></button>
        <div style={{ width:1, height:20, background:C.border }} />
        <button onClick={exportPng} title={t('layer_export_png')} className="p-1.5 rounded hover:bg-white/10"><Download size={14} style={{ color:C.textDim }} /></button>
        <button onClick={() => { if(docId&&layers.length>0) saveMut.mutate(buildSaveStructure()) }} className="px-3 py-1 rounded text-xs" style={{ background:C.accent, color:'#fff' }}>{saveMut.isPending ? t('layer_saving') : t('common_save')}</button>
      </>}
      menus={paintsharpMenus(t, {
        onSave:   () => { if(docId&&layers.length>0) saveMut.mutate(buildSaveStructure()) },
        onExport: exportPng, exportLabel: t('menu_export_png'),
        fileExtra: [
          { label: t('menu_export_jpeg'),   onClick: () => exportImage('jpeg') },
          'sep',
          { label: t('layer_import_image'), onClick: () => { void importImageFromPicker() } },
        ],
        onClose:  () => { if(docId&&layers.length>0) saveMut.mutate(buildSaveStructure()); navigate('/paintsharp/layer') },
        onUndo: undo, onRedo: redo, canUndo: undoCount>0, canRedo: redoCount>0,
        editExtra: [
          { label: t('layer_cut'),   onClick: () => copySelection(true),  shortcut: 'Ctrl+X' },
          { label: t('layer_copy'),  onClick: () => copySelection(false), shortcut: 'Ctrl+C' },
          { label: t('layer_paste'), onClick: () => pasteAsLayer(),       shortcut: 'Ctrl+V', disabled: !clipboardRef.current },
          'sep',
          { label: t('layer_fill_fg'),   onClick: () => fillSelection(false), shortcut: 'Alt+⌫' },
          { label: t('layer_clear_sel'), onClick: () => fillSelection(true),  shortcut: 'Suppr', disabled: !hasSel },
        ],
        extraMenus: [
          { label: t('menu_image'), items: [
            { label: t('layer_image_crop_sel'), onClick: cropToSelection, disabled: !hasSel || embedded },
            'sep',
            { label: t('layer_image_rot90cw'),  onClick: () => transformDocument({ kind: 'rot90cw' }),  disabled: embedded },
            { label: t('layer_image_rot90ccw'), onClick: () => transformDocument({ kind: 'rot90ccw' }), disabled: embedded },
            { label: t('layer_image_rot180'),   onClick: () => transformDocument({ kind: 'rot180' }) },
            'sep',
            { label: t('layer_image_flip_h'),   onClick: () => transformDocument({ kind: 'flipH' }) },
            { label: t('layer_image_flip_v'),   onClick: () => transformDocument({ kind: 'flipV' }) },
            'sep',
            { label: t('layer_flatten'),    onClick: flattenImage, shortcut: 'Ctrl+Shift+E' },
            { label: t('layer_fit_screen'), onClick: fitToScreen },
          ]},
          { label: t('menu_layer'), items: [
            { label: t('layer_new_layer'), onClick: addLayer },
            { label: t('layer_duplicate'), onClick: () => activeId && duplicateLayer(activeId), shortcut: 'Ctrl+J' },
            { label: t('layer_delete'),    onClick: () => activeId && deleteLayer(activeId), disabled: layers.length<=1 },
            'sep',
            { label: t('layer_group'),      onClick: () => activeId && groupLayer(activeId), shortcut: 'Ctrl+G' },
            { label: t('layer_ungroup'),    onClick: () => activeId && ungroupLayer(activeId), shortcut: 'Ctrl+Shift+G', disabled: !activeLayer?.children },
            { label: t('layer_merge_down'), onClick: () => activeId && mergeDown(activeId), shortcut: 'Ctrl+E', disabled: !activeId || !canMergeDown(activeId) },
            'sep',
            { label: t('layer_layer_flip_h'), onClick: () => transformLayer('flipH'),  disabled: !activeLayer || !!activeLayer.children || activeLayer.locked },
            { label: t('layer_layer_flip_v'), onClick: () => transformLayer('flipV'),  disabled: !activeLayer || !!activeLayer.children || activeLayer.locked },
            { label: t('layer_layer_rot180'), onClick: () => transformLayer('rot180'), disabled: !activeLayer || !!activeLayer.children || activeLayer.locked },
            'sep',
            { label: t('layer_mask_add'),  onClick: () => activeId && (activeLayer?.mask?.enabled ? removeMask(activeId) : addMask(activeId)) },
          ]},
          { label: t('menu_select'), items: [
            { label: t('layer_select_all'),      onClick: selectAll,       shortcut: 'Ctrl+A' },
            { label: t('layer_deselect'),        onClick: deselect,        shortcut: 'Ctrl+D', disabled: !hasSel },
            { label: t('layer_select_reselect'), onClick: reselect,        shortcut: 'Ctrl+Shift+D' },
            { label: t('layer_select_invert'),   onClick: invertSelection, shortcut: 'Ctrl+Shift+I' },
            'sep',
            { label: t('layer_select_from_alpha'), onClick: selectFromAlpha },
            'sep',
            { label: t('layer_select_grow'),    onClick: () => growSelection(2),    disabled: !hasSel },
            { label: t('layer_select_shrink'),  onClick: () => shrinkSelection(2),  disabled: !hasSel },
            { label: t('layer_select_feather'), onClick: () => featherSelection(4), disabled: !hasSel },
          ]},
          { label: t('menu_filter'), items: [
            // Interactive panel (blur/sharpen/noise with live sliders).
            { label: t('layer_filter_gallery'), onClick: () => { setPanelsHidden(false); dockApi.current?.activate('filters') } },
            'sep',
            // Full Photoshop-style gallery, grouped (headers disabled). Filters with
            // tunable parameters open a floating dialog (…); the rest apply in one click.
            ...FILTER_GROUPS.flatMap(g => [
              { label: `- ${t(g.nameKey)} -`, disabled: true } as const,
              ...g.filters.map(f => ({
                label: f.params.length ? `${t(f.nameKey)}…` : t(f.nameKey),
                onClick: () => openFilter(f),
              })),
              'sep' as const,
            ]),
          ]},
        ],
        onZoomIn:  () => zoomAtPoint((viewportRef.current?.clientWidth??600)/2, (viewportRef.current?.clientHeight??400)/2, 1.2),
        onZoomOut: () => zoomAtPoint((viewportRef.current?.clientWidth??600)/2, (viewportRef.current?.clientHeight??400)/2, 0.8),
        onFit:     fitToScreen,
        viewExtra: [
          { label: t('layer_zoom_100'), onClick: () => setZoomAt(viewSizeRef.current.w/2, viewSizeRef.current.h/2, 1), shortcut: 'Ctrl+1' },
          { label: `${pixelGrid ? '✓ ' : ''}${t('layer_pixel_grid')}`, onClick: () => setPixelGrid(v => !v) },
          { label: t('layer_toggle_tabs'), onClick: () => setPanelsHidden(v => !v) },
        ],
      })}
      optionsBar={<>
        <span style={{ color:C.text, minWidth:64 }}>{toolLabel(t, tool)}</span>
        <div style={{ width:1, height:15, background:C.border }} />
        {(tool==='brush' || tool==='eraser') ? (
          <>
            <OptNum label={t('layer_brush_size')}       value={brushSize}  min={1} max={500} suffix="px" onChange={handleSetBrushSize} C={C} />
            <OptNum label={t('layer_brush_hardness')}   value={brushHard}  min={0} max={100} suffix="%"  onChange={setBrushHard}        C={C} />
            <OptNum label={t('layer_brush_opacity')}    value={brushOpac}  min={0} max={100} suffix="%"  onChange={setBrushOpac}        C={C} />
            <OptNum label={t('layer_brush_flow')}       value={brushFlow}  min={1} max={100} suffix="%"  onChange={setBrushFlow}        C={C} />
            <OptNum label={t('layer_brush_stabilizer')} value={stabilizer} min={0} max={100} suffix="%"  onChange={setStabilizer}       C={C} />
            {(inputKind==='pen'||inputKind==='touch') && (
              <span className="flex items-center gap-1" style={{ color:C.accent }}>
                {inputKind==='pen' ? <PenTool size={11}/> : <Fingerprint size={11}/>}{Math.round(inputPressure*100)}%
              </span>
            )}
          </>
        ) : (tool==='crop') ? (
          <>
            <span style={{ color:C.textDim }}>
              {cropRect && cropRect.w >= 1 && cropRect.h >= 1
                ? `${Math.round(cropRect.w)} × ${Math.round(cropRect.h)} px`
                : t('layer_crop_hint')}
            </span>
            <button onClick={applyCrop} disabled={!cropRect || cropRect.w < 1 || cropRect.h < 1}
                    className="flex items-center gap-1 px-2 py-0.5 rounded text-[11px] disabled:opacity-40"
                    style={{ background:C.accent, color:'#fff' }}>
              <Check size={11}/>{t('layer_crop_apply')}
            </button>
            <button onClick={() => setCropRect(null)} disabled={!cropRect}
                    className="flex items-center gap-1 px-2 py-0.5 rounded text-[11px] disabled:opacity-40"
                    style={{ background:'#2c2c2c', color:C.textDim, border:'1px solid #3a3a3a' }}>
              <X size={11}/>{t('layer_crop_cancel')}
            </button>
          </>
        ) : (tool==='magic' || tool==='fill') ? (
          <>
            <OptNum label={t('layer_wand_tolerance')} value={wandTol} min={0} max={255} onChange={setWandTol} C={C} />
            {tool==='magic' && (
              <button onClick={() => setWandContig(v => !v)}
                      title={wandContig ? t('layer_wand_contiguous') : t('layer_wand_global')}
                      className="px-2 py-0.5 rounded text-[10px]"
                      style={{ background: wandContig ? C.accent : '#2c2c2c', color: wandContig ? '#fff' : C.textDim,
                               border: `1px solid ${wandContig ? C.accent : '#3a3a3a'}` }}>
                {t('layer_wand_contiguous')}
              </button>
            )}
            {tool==='magic' && <span style={{ color:C.textDim }}>{t('layer_sel_mode_hint')}</span>}
          </>
        ) : (tool==='rect-sel' || tool==='ellipse-sel' || tool==='lasso') ? (
          <span style={{ color:C.textDim }}>{t('layer_sel_mode_hint')}</span>
        ) : (tool==='text') ? (
          <>
            <FontSizeField theme="dark" height={26} fontSize={11} fontWidth={140} sizeWidth={66}
              font={fontFamily} onFontChange={setFontFamily} fonts={FONT_FAMILIES}
              size={String(fontSize)} onSizeChange={v => setFontSize(Math.max(4, parseInt(v, 10) || fontSize))}
              sizes={[8, 10, 12, 14, 18, 24, 36, 48, 72, 96, 144, 288]} minSize={4} maxSize={2000} />
            <span style={{ color:C.textDim }}>{t('layer_text_hint')}</span>
          </>
        ) : (tool==='zoom' || tool==='rotate' || tool==='hand') ? (
          <span style={{ color:C.textDim }}>{Math.round(viewState.zoom*100)}% · {Math.round(viewRot*180/Math.PI)}°</span>
        ) : (
          <span style={{ color:C.textDim }}>{t('layer_adjust_hint')}</span>
        )}</>}
      toolRail={<>
          {/* Photoshop-shaped rail: one button per family, sub-tools behind a
              flyout (long press, right click, or the corner triangle). Entries the
              editor cannot perform yet are greyed rather than hidden. */}
          {/* `flex:1` + `minHeight:0` so the rail measures the column it actually
              has, not its own content - otherwise it collapses families away as if
              the viewport were tiny. It doubles as the spacer above the swatches. */}
          <ToolRail
            t={t}
            tool={toolId}
            onSelect={setToolId}
            disabledTools={unimplementedTools}
            style={{ flex: 1, minHeight: 0 }}
          />

          {/* Indicateur du périphérique détecté (stylet / tactile) */}
          {(inputKind === 'pen' || inputKind === 'touch') && (
            <div className="flex flex-col items-center mb-1"
                 title={inputKind === 'pen' ? t('layer_pen_detected') : t('layer_touch_detected')}>
              {inputKind === 'pen'
                ? <PenTool size={13} style={{ color:C.accent }} />
                : <Fingerprint size={13} style={{ color:C.accent }} />}
              <span className="text-[10px] mt-0.5" style={{ color:C.accent }}>
                {Math.round(inputPressure*100)}
              </span>
            </div>
          )}

          {/* Déclencheur du sélecteur de pinceaux (visible quand le pinceau/la gomme est actif) */}
          {(tool === 'brush' || tool === 'eraser') && (
            <button onClick={() => setBrushStudioOpen(v => !v)} title={t('layer_brush_studio')}
                    className="relative w-8 h-8 mb-1 flex items-center justify-center rounded hover:bg-white/10"
                    style={{ outline: brushStudioOpen ? `1px solid ${C.accent}` : 'none' }}>
              <BrushTriggerThumb brush={BRUSH_PRESETS.find(b => b.id === brushPreset) ?? DEFAULT_BRUSH}
                                 dyn={brushDyn} size={brushSize} opac={brushOpac} flow={brushFlow} />
            </button>
          )}

          {/* Foreground / background swatches with swap (X) and defaults (D). */}
          <ColorSwatches
            t={t} C={C}
            fg={fgColor} bg={bgColor}
            onFg={hex => { setFgColor(hex); pushColorHistory(hex) }}
            onBg={setBgColor}
            onSwap={swapColors} onReset={resetColors}
            history={colorHistory} onPickHistory={setFgColor}
            railBg={C.toolbar}
          />
          <span className="text-[10px] mb-1" style={{ color:C.textDim }}>
            {Math.round(viewState.zoom*100)}%
          </span></>}
      statusBar={<>
        <span>{t('layer_count', { count: layers.length })}</span>
        <span>{docDims ? `${docDims.w}×${docDims.h}` : `${doc?.width}×${doc?.height}`}</span>
        <span>{doc?.color_mode?.toUpperCase()} · {doc?.dpi} DPI</span>
        <div className="flex-1" />
        {selection && <span>{t('layer_selection_size', { w: selection.w, h: selection.h })}</span>}
        {/* Rotation controls */}
        <div className="flex items-center gap-1">
          <button title={t('layer_rotate_ccw')}
                  onClick={() => { const r = viewRot - Math.PI/12; rotRef.current = r; setViewRot(r) }}
                  className="flex items-center justify-center rounded hover:bg-white/10" style={{ width:14, height:14 }}>
            <RotateCcw size={10} />
          </button>
          <button title={t('layer_rotate_reset')}
                  onClick={() => { rotRef.current = 0; setViewRot(0) }}
                  className="w-9 text-center rounded hover:bg-white/10"
                  style={{ color: Math.abs(viewRot) > 1e-3 ? C.accent : C.textDim }}>
            {Math.round(viewRot * 180 / Math.PI)}°
          </button>
          <button title={t('layer_rotate_cw')}
                  onClick={() => { const r = viewRot + Math.PI/12; rotRef.current = r; setViewRot(r) }}
                  className="flex items-center justify-center rounded hover:bg-white/10"
                  style={{ width:14, height:14, transform:'scaleX(-1)' }}>
            <RotateCcw size={10} />
          </button>
        </div>
        <div style={{ width:1, height:12, background:C.border }} />
        {/* Zoom controls */}
        <div className="flex items-center gap-1">
          <button title={t('layer_zoom_out')}
                  onClick={() => setViewState(prev => {
                    const nz = Math.max(0.02, prev.zoom * 0.8)
                    const vp = viewportRef.current
                    if (!vp) return { ...prev, zoom: nz }
                    const { width, height } = vp.getBoundingClientRect()
                    return { zoom: nz, panX: width/2-(width/2-prev.panX)*(nz/prev.zoom), panY: height/2-(height/2-prev.panY)*(nz/prev.zoom) }
                  })}
                  className="flex items-center justify-center rounded hover:bg-white/10" style={{ width:14, height:14 }}>
            <ZoomOut size={10} />
          </button>
          <button className="w-11 text-center rounded hover:bg-white/10" title={t('layer_zoom_presets')}
                  onClick={e => zoomMenu.open(e, [
                    ...ZOOM_PRESETS.map(z => ({
                      label: `${Math.round(z * 1000) / 10} %`,
                      onClick: () => setZoomAt(viewSizeRef.current.w / 2, viewSizeRef.current.h / 2, z),
                    } as CtxItem)),
                    'sep' as CtxItem,
                    { label: t('layer_fit_screen'), onClick: fitToScreen } as CtxItem,
                  ])}>
            {Math.round(viewState.zoom*100)}%
          </button>
          {zoomMenu.menu}
          <button title={t('layer_zoom_in')}
                  onClick={() => setViewState(prev => {
                    const nz = Math.min(20, prev.zoom * 1.2)
                    const vp = viewportRef.current
                    if (!vp) return { ...prev, zoom: nz }
                    const { width, height } = vp.getBoundingClientRect()
                    return { zoom: nz, panX: width/2-(width/2-prev.panX)*(nz/prev.zoom), panY: height/2-(height/2-prev.panY)*(nz/prev.zoom) }
                  })}
                  className="flex items-center justify-center rounded hover:bg-white/10" style={{ width:14, height:14 }}>
            <ZoomIn size={10} />
          </button>
          <button title={t('layer_fit_screen')}
                  onClick={() => {
                    const vp = viewportRef.current
                    if (!vp) return
                    const { width, height } = vp.getBoundingClientRect()
                    const { w, h } = docSize.current
                    const zoom = Math.max(0.05, Math.min(1.5, Math.min((width-60)/w,(height-60)/h)))
                    setViewState({ zoom, panX:(width-w*zoom)/2, panY:(height-h*zoom)/2 })
                    rotRef.current = 0; setViewRot(0)
                  }}
                  className="px-1 rounded hover:bg-white/10" style={{ fontSize:8 }}>
            {t('layer_fit_short')}
          </button>
        </div></>}>
        <DockArea
          theme={C}
          className="flex flex-1 min-w-0" style={{ order:2 }}
          viewportRef={viewportRef} viewportBg="#141414"
          storageKey="kubuno:paintsharp:dockLayout" hidden={panelsHidden}
          moveTitle={t('layer_dock_move')} controllerRef={dockApi}
          defaultArrangement={{ right: [['navigator'],['layers'],['brush','adjust','filters']] }}
          panels={dockPanels}>
          <canvas ref={canvasRef}
                  className="absolute inset-0 w-full h-full"
                  style={{ cursor, touchAction: 'none',
                           userSelect: 'none', WebkitUserSelect: 'none',
                           WebkitTouchCallout: 'none' } as React.CSSProperties}
                  onPointerDown={onPointerDown}
                  onPointerMove={onPointerMove}
                  onPointerUp={onPointerUp}
                  onPointerCancel={onPointerUp}
                  onPointerLeave={clearCursor}
                  onDoubleClick={e => {
                    const h = getTool(toolIdRef.current)
                    const rect = canvasRef.current?.getBoundingClientRect()
                    if (!h?.onDoubleClick || !rect) return
                    e.preventDefault()
                    h.onDoubleClick(makeToolCtx(), toolPointer(e as unknown as React.PointerEvent, e.clientX - rect.left, e.clientY - rect.top))
                  }}
                  onContextMenu={e => { if (tool === 'zoom') e.preventDefault() }}
                  onDragOver={e => { if (e.dataTransfer.types.includes('Files')) e.preventDefault() }}
                  onDrop={e => {
                    const f = e.dataTransfer.files?.[0]
                    if (f && f.type.startsWith('image/')) { e.preventDefault(); importImageAsLayer(f) }
                  }} />
          <canvas ref={overlayRef}
                  className="absolute inset-0 w-full h-full pointer-events-none" />
          {textEdit && (() => {
            const [sx, sy] = docToScreen(textEdit.dx, textEdit.dy)
            const z = viewState.zoom
            return (
              <div ref={textBoxRef} contentEditable suppressContentEditableWarning
                   onInput={e => setTextValue((e.target as HTMLDivElement).innerText)}
                   onPointerDown={e => e.stopPropagation()}
                   onKeyDown={e => {
                     e.stopPropagation() // don't trigger global tool shortcuts while typing
                     if (e.key === 'Escape') { e.preventDefault(); setTextEdit(null); setTextValue('') }
                     else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); commitText() }
                   }}
                   onBlur={commitText}
                   className="absolute z-30 outline-none"
                   style={{ left: sx, top: sy, color: fgColor, fontFamily,
                            fontSize: fontSize * z, lineHeight: 1.25, whiteSpace: 'pre',
                            border: `1px dashed ${C.accent}`, padding: '0 1px', minWidth: 4,
                            cursor: 'text', caretColor: fgColor,
                            transform: viewRot ? `rotate(${viewRot}rad)` : undefined,
                            transformOrigin: 'top left' }} />
            )
          })()}
        </DockArea>
        {filterDialog && (
          <FilterDialog
            def={filterDialog.def}
            values={filterDialog.values}
            preview={filterDialog.preview}
            accent={C.accent}
            t={t}
            onChange={v => { setFilterDialog(d => d ? { ...d, values: v } : d); previewFilter(v, filterDialog.preview) }}
            onTogglePreview={on => { setFilterDialog(d => d ? { ...d, preview: on } : d); previewFilter(filterDialog.values, on) }}
            onApply={commitFilter}
            onCancel={() => closeFilterDialog(false)}
          />
        )}
        {brushStudioOpen && (
          <BrushStudio
            t={t} accent={C.accent} color={fgColor}
            activeId={brushPreset} dyn={brushDyn}
            size={brushSize} hard={brushHard} opac={brushOpac} flow={brushFlow} stabilizer={stabilizer}
            onSelect={selectBrush} onSetDyn={setBrushDyn}
            onSetSize={handleSetBrushSize} onSetHard={setBrushHard} onSetOpac={setBrushOpac}
            onSetFlow={setBrushFlow} onSetStabilizer={setStabilizer}
            onClose={() => setBrushStudioOpen(false)}
          />
        )}
    </Shell>
  )
}
