import type { TFunction } from 'i18next'
import { type LayerStructureItem, type LayerDocument } from '../../api'
import { type FilterFn, type FilterDef } from '../layerFilters'
import type { ToolContext, ToolPointer } from '../tools/handlers'
import type { ToolId } from '../tools/types'
import { type BrushPreset, type BrushDyn } from '../paint/brushPresets'
import { type Adjust } from '../imaging/adjustments'
import { type AdjustmentKind } from '../model/adjustmentLayers'
import { type Filter } from '../imaging/filters'
import type { Tool, UndoEntry, DocEntry, DocOp } from './types'
import type { RefObject, Dispatch, SetStateAction, PointerEvent } from 'react'

/** Everything the editor logic modules read from the component scope (state, refs, setters). */
export interface EditorState {
  activePtrId: RefObject<number | null>
  activeRef: RefObject<string | null>
  adjBaseRef: RefObject<{ id: string; px: Uint8Array; } | null>
  adjGray: boolean
  adjInvert: boolean
  adjust: Adjust
  adjustDirty: boolean
  antsPhase: RefObject<number>
  bgColor: string
  boRef: RefObject<number>
  brushFlow: number
  brushFlowRef: RefObject<number>
  brushHard: number
  brushOpac: number
  brushRef: RefObject<BrushPreset>
  bsRef: RefObject<number>
  canvasRef: RefObject<HTMLCanvasElement | null>
  clipboardRef: RefObject<{ w: number; h: number; px: Uint8Array; } | null>
  compositeScissor: RefObject<{ x0: number; y0: number; x1: number; y1: number; } | null>
  compositeVersion: RefObject<number>
  cropDrag: RefObject<{ mode: "new" | "move" | "nw" | "ne" | "se" | "sw"; sx: number; sy: number; start: { x: number; y: number; w: number; h: number; }; } | null>
  cropRectRef: RefObject<{ x: number; y: number; w: number; h: number; } | null>
  cursorPt: RefObject<{ x: number; y: number; } | null>
  dabCarry: RefObject<number>
  dabSeed: RefObject<number>
  dabSpriteCache: RefObject<Map<string, HTMLCanvasElement>>
  displayRaf: RefObject<number | null>
  doc: LayerDocument | undefined
  docId: string | undefined
  docSize: RefObject<{ w: number; h: number; }>
  dragPan: RefObject<{ sx: number; sy: number; px: number; py: number; } | null>
  dragRot: RefObject<{ startAngle: number; startRot: number; } | null>
  editingMask: boolean
  embedded: boolean
  fbPair: RefObject<[{ tex: WebGLTexture; fb: WebGLFramebuffer; }, { tex: WebGLTexture; fb: WebGLFramebuffer; }] | null>
  fbPoolAll: RefObject<{ tex: WebGLTexture; fb: WebGLFramebuffer; }[]>
  fbPoolFree: RefObject<{ tex: WebGLTexture; fb: WebGLFramebuffer; }[]>
  fgRef: RefObject<string>
  filtBaseRef: RefObject<{ id: string; px: Uint8Array; } | null>
  filter: Filter
  filterDialogBase: RefObject<{ id: string; px: Uint8Array; } | null>
  filterDialogRef: RefObject<{ def: FilterDef; values: Record<string, number>; preview: boolean; } | null>
  filterDirty: boolean
  filterPreviewRaf: RefObject<number | null>
  fontFamily: string
  fontSize: number
  gesture: RefObject<{ startDist: number; startAngle: number; startZoom: number; startRot: number; docMidX: number; docMidY: number; } | null>
  glRef: RefObject<WebGL2RenderingContext | null>
  inputKindRef: RefObject<"pen" | "touch" | "mouse" | null>
  inputPressureRef: RefObject<number>
  isDrawing: RefObject<boolean>
  lassoPts: RefObject<{ x: number; y: number; }[] | null>
  lastDabIdx: RefObject<number>
  lastPressurePush: RefObject<number>
  lastSelMask: RefObject<Uint8Array<ArrayBufferLike> | null>
  lastSrc: RefObject<number>
  layersRef: RefObject<LayerStructureItem[]>
  maskBase: RefObject<Uint8Array<ArrayBufferLike> | null>
  maskStroke: RefObject<{ maskId: string; hide: boolean; } | null>
  mipBuiltAt: RefObject<number>
  mipSrc: RefObject<number>
  mipVersion: RefObject<number>
  nudgeTimer: RefObject<number | null>
  overlayRef: RefObject<HTMLCanvasElement | null>
  penEverRef: RefObject<boolean>
  penTiltRef: RefObject<number>
  pixelGridRef: RefObject<boolean>
  pngCache: RefObject<Map<string, { v: number; png: string; }>>
  pressureSensRef: RefObject<boolean>
  progAdj: RefObject<WebGLProgram | null>
  progComp: RefObject<WebGLProgram | null>
  progDisp: RefObject<WebGLProgram | null>
  pushColorHistory: (hex: string) => void
  quadVAO: RefObject<WebGLVertexArrayObject | null>
  rawPt: RefObject<{ x: number; y: number; } | null>
  redoStack: RefObject<UndoEntry[]>
  rotRef: RefObject<number>
  saveMut: { mutate: (ls: LayerStructureItem[]) => void }
  selCanvas: RefObject<HTMLCanvasElement | null>
  selection: { x: number; y: number; w: number; h: number; } | null
  selMask: RefObject<Uint8Array<ArrayBufferLike> | null>
  selModeRef: RefObject<"replace" | "add" | "sub" | "intersect">
  selPathRef: RefObject<Path2D | null>
  selStart: RefObject<{ x: number; y: number; } | null>
  setActiveId: Dispatch<SetStateAction<string | null>>
  setAdjGray: Dispatch<SetStateAction<boolean>>
  setAdjInvert: Dispatch<SetStateAction<boolean>>
  setAdjust: Dispatch<SetStateAction<Adjust>>
  setBrushDyn: Dispatch<SetStateAction<BrushDyn>>
  setBrushFlow: Dispatch<SetStateAction<number>>
  setBrushHard: Dispatch<SetStateAction<number>>
  setBrushPreset: Dispatch<SetStateAction<string>>
  setBrushSize: Dispatch<SetStateAction<number>>
  setCropRect: Dispatch<SetStateAction<{ x: number; y: number; w: number; h: number; } | null>>
  setDocDims: Dispatch<SetStateAction<{ w: number; h: number; } | null>>
  setEditingMask: Dispatch<SetStateAction<boolean>>
  setFgColor: Dispatch<SetStateAction<string>>
  setFilter: Dispatch<SetStateAction<Filter>>
  setFilterDialog: Dispatch<SetStateAction<{ def: FilterDef; values: Record<string, number>; preview: boolean; } | null>>
  setHasSel: Dispatch<SetStateAction<boolean>>
  setInputKind: Dispatch<SetStateAction<"pen" | "touch" | "mouse" | null>>
  setInputPressure: Dispatch<SetStateAction<number>>
  setLayers: Dispatch<SetStateAction<LayerStructureItem[]>>
  setRedoCount: Dispatch<SetStateAction<number>>
  setSelection: Dispatch<SetStateAction<{ x: number; y: number; w: number; h: number; } | null>>
  setTextEdit: Dispatch<SetStateAction<{ dx: number; dy: number; } | null>>
  setTextValue: Dispatch<SetStateAction<string>>
  setThumbNonce: Dispatch<SetStateAction<number>>
  setTool: (t: Tool) => void
  setToolStatus: Dispatch<SetStateAction<string | null>>
  setUndoCount: Dispatch<SetStateAction<number>>
  setViewRot: Dispatch<SetStateAction<number>>
  setViewState: Dispatch<SetStateAction<{ zoom: number; panX: number; panY: number; }>>
  sizeTouched: RefObject<boolean>
  smoothPt: RefObject<{ x: number; y: number; } | null>
  soloMemory: RefObject<{ map: Map<string, boolean>; id: string; } | null>
  spaceHeld: RefObject<boolean>
  stabilizerRef: RefObject<number>
  strokeBBox: RefObject<{ x0: number; y0: number; x1: number; y1: number; } | null>
  strokeCanvasRef: RefObject<HTMLCanvasElement | null>
  strokeDirty: RefObject<{ x0: number; y0: number; x1: number; y1: number; } | null>
  strokeDocPts: RefObject<{ x: number; y: number; p: number; }[]>
  strokeFlushes: RefObject<number>
  strokePreviewRef: RefObject<{ layerId: string; isErase: boolean; } | null>
  strokeRaf: RefObject<number | null>
  strokeTexRef: RefObject<WebGLTexture | null>
  t: TFunction<"paintsharp", undefined>
  texEnsuredRef: RefObject<LayerStructureItem[] | null>
  textEdit: { dx: number; dy: number; } | null
  textures: RefObject<Map<string, WebGLTexture>>
  textValue: string
  texVersion: RefObject<Map<string, number>>
  toolGesture: RefObject<boolean>
  toolIdRef: RefObject<ToolId>
  toolPreview: RefObject<((ctx: CanvasRenderingContext2D) => void) | null>
  toolRef: RefObject<Tool>
  touchPts: RefObject<Map<number, { x: number; y: number; }>>
  UNDO_MAX_BYTES: number
  UNDO_MAX_ENTRIES: 60
  undoStack: RefObject<UndoEntry[]>
  velPrev: RefObject<{ x: number; y: number; t: number; } | null>
  viewportRef: RefObject<HTMLDivElement | null>
  viewSizeRef: RefObject<{ w: number; h: number; }>
  vsRef: RefObject<{ zoom: number; panX: number; panY: number; }>
  wandContigRef: RefObject<boolean>
  wandTolRef: RefObject<number>
  xf: RefObject<{ tx: number; ty: number; scale: number; rot: number; }>
  xfActive: RefObject<boolean>
  xfDrag: RefObject<{ mode: "move" | "scale" | "rotate"; downX: number; downY: number; start: { tx: number; ty: number; scale: number; rot: number; }; startDist: number; startAng: number; } | null>
  xfSnap: RefObject<Uint8Array<ArrayBufferLike> | null>
  zoomDrag: RefObject<{ x0: number; y0: number; startZoom: number; button: number; moved: boolean; } | null>
}

/** Every logic function contributed by the editor modules, shared across them. */
export interface EditorApi {
  entryBytes: (e: UndoEntry) => number
  createTex: (gl: WebGL2RenderingContext, id: string, w: number, h: number, white?: boolean) => void
  ensureTex: (gl: WebGL2RenderingContext) => void
  readTex: (id: string) => Uint8Array | null
  writeTex: (id: string, px: Uint8Array) => void
  readTexRect: (id: string, x: number, y: number, w: number, h: number) => Uint8Array | null
  writeTexRect: (id: string, x: number, y: number, w: number, h: number, px: Uint8Array) => void
  cropPixels: (src: Uint8Array, docW: number, x: number, y: number, w: number, h: number) => Uint8Array
  texToPng: (id: string) => string | undefined
  loadPngToTex: (id: string, dataUrl: string, at?: { x: number; y: number; }) => void
  buildSaveStructure: () => LayerStructureItem[]
  composeLayer: (gl: WebGL2RenderingContext, pc: WebGLProgram, w: number, h: number, srcTex: WebGLTexture, layerTex: WebGLTexture, dstFb: WebGLFramebuffer, opacity: number, mode: number, maskTex?: WebGLTexture | null, clipTex?: WebGLTexture | null) => void
  maskKey: (id: string) => string
  renderDisplay: () => void
  scheduleDisplay: () => void
  renderComposite: () => void
  trimUndo: () => void
  pushUndoEntry: (e: UndoEntry) => void
  pushUndo: (targetId?: string) => void
  pushUndoRect: (id: string, snap: Uint8Array, bbox: { x0: number; y0: number; x1: number; y1: number; }) => void
  captureDocState: () => DocEntry
  restoreDocState: (s: DocEntry) => void
  undo: () => void
  redo: () => void
  ensureAdjBase: () => Uint8Array | null
  resetAdjust: () => void
  applyAdjust: () => void
  ensureFiltBase: () => Uint8Array | null
  resetFilter: () => void
  applyFilter: () => void
  runFilterOnBase: (fn: FilterFn, base: Uint8Array) => Uint8Array | null
  applyLayerFilter: (fn: FilterFn) => void
  openFilter: (def: FilterDef) => void
  previewFilter: (values: Record<string, number>, on: boolean) => void
  commitFilter: () => void
  closeFilterDialog: (committed: boolean) => void
  rotAround: (cx: number, cy: number, ang: number) => [number, number]
  screenToBase: (cx: number, cy: number) => [number, number]
  screenToDoc: (cx: number, cy: number) => [number, number]
  docToScreen: (dx: number, dy: number) => [number, number]
  zoomAtPoint: (cx: number, cy: number, factor: number) => void
  setZoomAt: (cx: number, cy: number, newZoom: number) => void
  floodFill: (cx: number, cy: number) => void
  selModeFromEvent: (e: { shiftKey: boolean; altKey: boolean; }) => "replace" | "add" | "sub" | "intersect"
  combineSelection: (next: Uint8Array) => Uint8Array
  rebuildSelCanvas: () => void
  setSelectionMask: (mask: Uint8Array | null) => void
  deselect: () => void
  reselect: () => void
  selectAll: () => void
  invertSelection: () => void
  selectFromAlpha: () => void
  growSelection: (r: number) => void
  shrinkSelection: (r: number) => void
  featherSelection: (r: number) => void
  fillSelection: (clear: boolean) => void
  commitShapeSelection: (rect: { x: number; y: number; w: number; h: number; }, ellipse: boolean) => void
  commitLasso: (pts: { x: number; y: number; }[]) => void
  magicSelect: (cx: number, cy: number) => void
  drawSelectionOverlay: (ctx: CanvasRenderingContext2D) => void
  drawPixelGrid: (ctx: CanvasRenderingContext2D) => void
  drawCropOverlay: (ctx: CanvasRenderingContext2D) => void
  redrawOverlay: () => void
  xfPoint: (dx: number, dy: number) => [number, number]
  xfCornersScreen: () => [number, number][]
  applyXf: () => void
  enterTransform: () => void
  commitTransform: () => void
  cancelTransform: () => void
  drawTransformOverlay: (ctx: CanvasRenderingContext2D) => void
  pickColor: (cx: number, cy: number, keepTool?: boolean) => void
  exportImage: (format: "png" | "jpeg") => void
  exportPng: () => void
  drawNavThumb: (canvas: HTMLCanvasElement) => void
  navCenter: (docX: number, docY: number) => void
  fitToScreen: () => void
  makeToolCtx: () => ToolContext
  toolPointer: (e: React.PointerEvent, sx: number, sy: number) => ToolPointer
  overlayCtx: () => CanvasRenderingContext2D | null
  repaintOverlay: () => void
  drawCursor: (cx: number, cy: number) => void
  clearCursor: () => void
  ensureStrokeTex: (gl: WebGL2RenderingContext, w: number, h: number) => WebGLTexture
  uploadStrokeTex: (gl: WebGL2RenderingContext, w: number, h: number) => void
  uploadStrokeDirty: (gl: WebGL2RenderingContext) => { x0: number; y0: number; x1: number; y1: number; } | null
  scheduleStrokeFlush: () => void
  quantizeRadius: (r: number) => number
  getDabSprite: (r: number, hardness: number, color: string, erase: boolean) => HTMLCanvasElement
  markStrokeDirty: (x: number, y: number, r: number) => void
  stampDab: (ctx: CanvasRenderingContext2D, bp: BrushPreset, x: number, y: number, radius: number, alpha: number, color: string, erase: boolean) => void
  stampStroke: (erase: boolean, clear: boolean, final?: boolean) => void
  tiltFactor: (e: { tiltX?: number; tiltY?: number; altitudeAngle?: number; }) => number
  samplePressure: (pointerType: string, rawPressure: number, sx: number, sy: number, now: number) => number
  reportInput: (e: React.PointerEvent, force?: boolean) => void
  getEffectivePressure: (e: React.PointerEvent) => number
  initBrushStroke: (cx: number, cy: number, erase: boolean, pressure: number) => void
  stabilizeStep: (rawX: number, rawY: number) => { x: number; y: number; } | null
  stabilizerCatchUp: (push: (x: number, y: number) => void) => void
  extendBrushStroke: (cx: number, cy: number, pressure: number) => void
  mergeBrushStroke: (erase: boolean) => void
  clearBrushStroke: () => void
  blendMaskPreview: () => void
  initMaskStroke: (cx: number, cy: number, erase: boolean, pressure: number) => void
  extendMaskStroke: (cx: number, cy: number, pressure: number) => void
  mergeMaskStroke: () => void
  clearMaskStroke: () => void
  abortBrushStroke: () => void
  beginGesture: () => void
  updateGesture: () => void
  commitText: () => void
  onPointerDown: (e: React.PointerEvent) => void
  onPointerMove: (e: React.PointerEvent) => void
  onPointerUp: (e: React.PointerEvent) => void
  pinBackground: (nodes: LayerStructureItem[]) => LayerStructureItem[]
  addLayer: () => void
  addAdjustmentLayer: (kind: AdjustmentKind) => void
  deleteLayer: (id: string) => void
  updateLayer: (id: string, patch: Partial<LayerStructureItem>) => void
  cloneNode: (node: LayerStructureItem) => LayerStructureItem
  duplicateLayer: (id: string) => void
  groupLayer: (id: string) => void
  ungroupLayer: (id: string) => void
  toggleClip: (id: string) => void
  setLayerColor: (id: string, colorLabel: string | undefined) => void
  locate: (tree: LayerStructureItem[], id: string) => { list: LayerStructureItem[]; index: number; } | null
  canMergeDown: (id: string) => boolean
  readCompositePixels: () => Uint8Array | null
  compositeToPng: () => string
  bakePair: (lower: LayerStructureItem, upper: LayerStructureItem) => Uint8Array | null
  mergeDown: (id: string) => void
  flattenImage: () => void
  transformDocument: (op: DocOp) => void
  applyCrop: () => void
  cropToSelection: () => void
  transformLayer: (kind: "flipH" | "flipV" | "rot180") => void
  nudgeLayer: (dx: number, dy: number) => void
  copySelection: (cut: boolean) => void
  pasteAsLayer: (name?: string) => void
  layerViaCopy: () => void
  importImageAsLayer: (file: File) => void
  importImageFromPicker: () => Promise<void>
  soloLayer: (id: string) => void
  reorderLayers: (dragId: string, targetId: string, after: boolean, intoGroup?: boolean) => void
  paintLayerThumb: (canvas: HTMLCanvasElement, id: string) => void
  addMask: (id: string) => void
  removeMask: (id: string) => void
  selectBrush: (id: string) => void
  handleSetBrushSize: (v: number) => void
}
