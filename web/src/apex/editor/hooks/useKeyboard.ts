import { useEffect, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type VectorPageData, type PathPoint, type VectorElement } from '../../../api'
import { type RawSample, StrokeStabilizer } from '../../apexFreehand'
import { CanvasState, PenProgress, SHAPES_MENU, ShapeEntry, Tool } from '../common'
import { translateEl } from '../pathEdit'
import { NodeHit } from '../render'
import { SnapCand } from '../snap'

export interface UseKeyboardParams {
  averageNodes: () => void
  centerArtboard: (data: VectorPageData) => void
  commitPenPath: (points: PathPoint[], closed: boolean) => void
  copySel: () => void
  deleteNode: () => void
  deleteSel: () => void
  dragRef: RefObject<{ type: "pan" | "move" | "create" | "resize" | "rotate" | "radius" | "marquee" | "nodemarquee" | "node" | "viewrotate" | "gradient" | "freehand" | "newguide" | "guide" | "symcenter"; startX: number; startY: number; canvasX: number; canvasY: number; handleIdx?: number; snapshot?: VectorElement; newEl?: VectorElement; shape?: Tool; moves?: VectorElement[]; cx?: number; cy?: number; startRot?: number; startAng?: number; moved?: boolean; nodeHit?: NodeHit; nodeGroup?: number[]; breakSym?: boolean; w0x?: number; w0y?: number; gradHandle?: "start" | "end" | number; guideType?: "h" | "v"; guideId?: string; symTargets?: string[]; snapTg?: { xs: SnapCand[]; ys: SnapCand[]; }; dupIds?: string[]; origIds?: string[]; symPtInv?: (x: number, y: number) => { x: number; y: number; }; rotates?: VectorElement[]; scales?: VectorElement[]; resizeCtx?: { px: number; py: number; ang: number; lx: number; ly: number; lw: number; lh: number; handle: number; }; } | null>
  duplicateSel: () => void
  freehandRef: RefObject<{ samples: RawSample[]; stab: StrokeStabilizer; pen: boolean; } | null>
  groupSel: () => void
  hideSel: () => void
  joinSel: () => void
  lockSel: () => void
  makeClipMask: () => void
  nodeSelRef: RefObject<number[]>
  pageDataRef: RefObject<VectorPageData>
  pasteHandledRef: RefObject<boolean>
  pasteInPlace: () => void
  pasteInPlaceRef: RefObject<boolean>
  pasteSel: () => void
  penRef: RefObject<PenProgress | null>
  pushHistory: () => void
  redo: () => void
  releaseClipMask: () => void
  reorder: (mode: "front" | "back" | "forward" | "backward") => void
  selectAll: () => void
  selectedIdsRef: RefObject<string[]>
  setCs: Dispatch<SetStateAction<CanvasState>>
  setCurShape: Dispatch<SetStateAction<ShapeEntry>>
  setFreehandTick: Dispatch<SetStateAction<number>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setPenProgress: (p: PenProgress | null) => void
  setRulersOn: Dispatch<SetStateAction<boolean>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  setTool: Dispatch<SetStateAction<Tool>>
  showAll: () => void
  toolRef: RefObject<Tool>
  undo: () => void
  ungroupSel: () => void
  unlockAll: () => void
  zoom100: () => void
}

export function useKeyboard(p: UseKeyboardParams) {
  const {
    averageNodes, centerArtboard, commitPenPath, copySel, deleteNode, deleteSel, dragRef, duplicateSel,
    freehandRef, groupSel, hideSel, joinSel, lockSel, makeClipMask, nodeSelRef, pageDataRef, pasteHandledRef,
    pasteInPlace, pasteInPlaceRef, pasteSel, penRef, pushHistory, redo, releaseClipMask, reorder, selectAll,
    selectedIdsRef, setCs, setCurShape, setFreehandTick, setPageData, setPenProgress, setRulersOn,
    setSelectedIds, setTool, showAll, toolRef, undo, ungroupSel, unlockAll, zoom100,
  } = p


  // ── Keyboard ─────────────────────────────────────────────────────────────────
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement) return
      const mod = e.ctrlKey || e.metaKey
      const k = e.key.toLowerCase()

      // ── Ctrl/Cmd shortcuts ──
      if (mod) {
        if (k === 'z') { e.preventDefault(); e.shiftKey ? redo() : undo(); return }
        if (k === 'y') { e.preventDefault(); redo(); return }
        if (k === 'd') { e.preventDefault(); duplicateSel(); return }
        if (k === 'c') { e.preventDefault(); copySel(); return }
        // Not preventDefault'ed on purpose: the browser's `paste` event is the only
        // way to reach clipboard images. The timeout covers the case where no such
        // event reaches us (no focused document) - then paste elements internally.
        if (k === 'v') {
          pasteInPlaceRef.current = e.shiftKey
          pasteHandledRef.current = false
          const inPlace = e.shiftKey
          setTimeout(() => { if (!pasteHandledRef.current) { if (inPlace) pasteInPlace(); else pasteSel() } }, 0)
          return
        }
        if (k === 'a') { e.preventDefault(); selectAll(); return }
        if (k === ']') { e.preventDefault(); reorder(e.shiftKey ? 'front' : 'forward'); return }
        if (k === '[') { e.preventDefault(); reorder(e.shiftKey ? 'back'  : 'backward'); return }
        if (k === '=' || k === '+') { e.preventDefault(); setCs(p => ({ ...p, zoom: Math.min(20, p.zoom * 1.2) })); return }
        if (k === '-')              { e.preventDefault(); setCs(p => ({ ...p, zoom: Math.max(0.02, p.zoom * 0.8) })); return }
        if (k === '0')              { e.preventDefault(); centerArtboard(pageDataRef.current); return }
        if (k === '1')              { e.preventDefault(); zoom100(); return }
        if (k === '2')              { e.preventDefault(); e.altKey ? unlockAll() : lockSel(); return }
        if (k === '3')              { e.preventDefault(); e.altKey ? showAll() : hideSel(); return }
        if (k === 'g')              { e.preventDefault(); e.shiftKey ? ungroupSel() : groupSel(); return }
        if (k === '7')              { e.preventDefault(); e.altKey ? releaseClipMask() : makeClipMask(); return }
        if (k === 'j')              { e.preventDefault(); e.altKey ? averageNodes() : joinSel(); return }
        if (k === 'r')              { e.preventDefault(); setRulersOn(v => !v); return }
        return
      }

      // ── Tool shortcuts ──
      if (k === 'v') { setPenProgress(null); setTool('select') }
      else if (k === 'a') { setPenProgress(null); setTool('node') }
      else if (k === 'm' || k === 'r') { setPenProgress(null); setTool('rect'); setCurShape(SHAPES_MENU[0]) }
      else if (k === 'l') { setPenProgress(null); setTool('ellipse'); setCurShape(SHAPES_MENU.find(s => s.id === 'ellipse')!) }
      else if (k === '\\') { setPenProgress(null); setTool('line') }
      else if (k === 'p') setTool('pen')
      else if (k === 'n') { setPenProgress(null); setTool('pencil') }
      else if (k === 'b') { setPenProgress(null); setTool('brush') }
      else if (k === 't') setTool('text')
      else if (k === 'i') { setPenProgress(null); setTool('eyedropper') }
      else if (k === 'z') { setPenProgress(null); setTool('zoom') }
      else if (k === 'h') { setPenProgress(null); setTool('hand') }

      if (e.key === 'Enter') {
        const pen = penRef.current
        if (pen && pen.points.length >= 2) commitPenPath(pen.points, false)
      }
      if (e.key === 'Escape') {
        if (penRef.current) { setPenProgress(null); return }
        if (freehandRef.current) { freehandRef.current = null; dragRef.current = null; setFreehandTick(tk => tk + 1); return }
        if (toolRef.current === 'node') { setTool('select'); return }
        setSelectedIds([])
      }
      if (e.key === 'Delete' || e.key === 'Backspace') {
        if (toolRef.current === 'node' && nodeSelRef.current.length && selectedIdsRef.current.length === 1) deleteNode()
        else deleteSel()
      }

      if (['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key) && selectedIdsRef.current.length > 0) {
        e.preventDefault()
        if (!e.repeat) pushHistory()
        const d = e.shiftKey ? 10 : 1
        const dx = e.key === 'ArrowLeft' ? -d : e.key === 'ArrowRight' ? d : 0
        const dy = e.key === 'ArrowUp'   ? -d : e.key === 'ArrowDown'  ? d : 0
        setPageData(prev => ({ ...prev, elements: prev.elements.map(el =>
          selectedIdsRef.current.includes(el.id) ? translateEl(el, dx, dy) : el) }))
      }
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [commitPenPath, centerArtboard, undo, redo, duplicateSel, copySel, pasteSel, pasteInPlace, selectAll, reorder, deleteSel, pushHistory, groupSel, ungroupSel, makeClipMask, releaseClipMask, deleteNode, zoom100, lockSel, unlockAll, hideSel, showAll, joinSel, averageNodes])}
