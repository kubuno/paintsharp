import { useRef, useCallback, useState, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type VectorPageData, type VectorElement, type PathElement, type GroupElement } from '../../../api'
import { type TFunction } from 'i18next'
import { elBBox, pathBounds, reflectElement, rotateElementAround, selBBox } from '../geometry'
import { cloneEl, translateEl } from '../pathEdit'
import { newId } from '../common'

export interface UseEditActionsParams {
  pageDataRef: RefObject<VectorPageData>
  selectedIdsRef: RefObject<string[]>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function useEditActions(p: UseEditActionsParams) {
  const {
    pageDataRef, selectedIdsRef, setPageData, setSelectedIds, t,
  } = p


  // ── Undo / redo history (reference snapshots of pageData) ───────────────────
  // Every mutation goes through `setPageData(prev => ({ ...prev, … }))` and
  // builds fresh element objects - the same immutability contract the WeakMap
  // render caches rely on. Snapshots can therefore share structure: storing the
  // reference is enough, no structuredClone of the whole document (which used to
  // copy every embedded image data-URL on EVERY undoable action).
  const past   = useRef<VectorPageData[]>([])
  const future = useRef<VectorPageData[]>([])
  const pushHistory = useCallback(() => {
    past.current.push(pageDataRef.current)
    if (past.current.length > 60) past.current.shift()
    future.current = []
  }, [])
  const undo = useCallback(() => {
    const prev = past.current.pop(); if (!prev) return
    future.current.push(pageDataRef.current)
    setPageData(prev)
  }, [])
  const redo = useCallback(() => {
    const next = future.current.pop(); if (!next) return
    past.current.push(pageDataRef.current)
    setPageData(next)
  }, [])
  const clipboard = useRef<VectorElement[]>([])
  // Ctrl+V hands over to the browser's `paste` event (the only way to read image
  // data from another app); these carry the intent across and let the shortcut
  // fall back to the internal clipboard when no event arrives.
  const pasteInPlaceRef = useRef(false)
  const pasteHandledRef = useRef(false)

  // ── Object actions ─────────────────────────────────────────────────────────
  const reorder = useCallback((mode: 'front' | 'back' | 'forward' | 'backward') => {
    const sel = new Set(selectedIdsRef.current); if (!sel.size) return
    pushHistory()
    setPageData(prev => {
      let ordered = [...prev.elements].sort((a, b) => a.zIndex - b.zIndex)
      if (mode === 'front')      ordered = [...ordered.filter(e => !sel.has(e.id)), ...ordered.filter(e => sel.has(e.id))]
      else if (mode === 'back')  ordered = [...ordered.filter(e => sel.has(e.id)), ...ordered.filter(e => !sel.has(e.id))]
      else {
        const step = mode === 'forward' ? 1 : -1
        const idxs = ordered.map((e, i) => ({ id: e.id, i })).filter(o => sel.has(o.id)).map(o => o.i)
        for (const i of (step > 0 ? idxs.reverse() : idxs)) {
          const j = i + step
          if (j >= 0 && j < ordered.length && !sel.has(ordered[j].id)) [ordered[i], ordered[j]] = [ordered[j], ordered[i]]
        }
      }
      return { ...prev, elements: ordered.map((e, i) => ({ ...e, zIndex: i })) }
    })
  }, [pushHistory])

  const align = useCallback((mode: 'left'|'hcenter'|'right'|'top'|'vcenter'|'bottom') => {
    const sel = selectedIdsRef.current
    const pd  = pageDataRef.current
    const els = pd.elements.filter(e => sel.includes(e.id)); if (!els.length) return
    const ab  = pd.artboards[0]
    // ≥2 elements → align to the selection box; 1 element → align to the artboard.
    const ref = els.length >= 2 ? selBBox(els)! : { x: 0, y: 0, w: ab?.width ?? 1920, h: ab?.height ?? 1080 }
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      if (!sel.includes(el.id)) return el
      const b = elBBox(el); let dx = 0, dy = 0
      if (mode === 'left')         dx = ref.x - b.x
      else if (mode === 'hcenter') dx = (ref.x + ref.w/2) - (b.x + b.w/2)
      else if (mode === 'right')   dx = (ref.x + ref.w) - (b.x + b.w)
      else if (mode === 'top')     dy = ref.y - b.y
      else if (mode === 'vcenter') dy = (ref.y + ref.h/2) - (b.y + b.h/2)
      else                         dy = (ref.y + ref.h) - (b.y + b.h)
      return translateEl(el, dx, dy)
    }) }))
  }, [pushHistory])

  const distribute = useCallback((axis: 'h' | 'v') => {
    const sel = selectedIdsRef.current
    const els = pageDataRef.current.elements.filter(e => sel.includes(e.id)); if (els.length < 3) return
    const arr = els.map(e => ({ id: e.id, b: elBBox(e) }))
      .sort((a, b) => axis === 'h' ? (a.b.x + a.b.w/2) - (b.b.x + b.b.w/2) : (a.b.y + a.b.h/2) - (b.b.y + b.b.h/2))
    const c = (b: {x:number;y:number;w:number;h:number}) => axis === 'h' ? b.x + b.w/2 : b.y + b.h/2
    const firstC = c(arr[0].b), lastC = c(arr[arr.length-1].b)
    const gap = (lastC - firstC) / (arr.length - 1)
    const delta = new Map(arr.map((o, i) => [o.id, (firstC + gap*i) - c(o.b)]))
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      const d = delta.get(el.id); if (d == null) return el
      return translateEl(el, axis === 'h' ? d : 0, axis === 'h' ? 0 : d)
    }) }))
  }, [pushHistory])

  const flip = useCallback((axis: 'h' | 'v') => {
    const sel = selectedIdsRef.current
    const els = pageDataRef.current.elements.filter(e => sel.includes(e.id)); if (!els.length) return
    const bb = selBBox(els)!; const cx = bb.x + bb.w/2, cy = bb.y + bb.h/2
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      if (!sel.includes(el.id)) return el
      if (el.type === 'path') {
        const pts = (el as PathElement).points.map(p => ({
          ...p,
          x: axis === 'h' ? 2*cx - p.x : p.x,
          y: axis === 'v' ? 2*cy - p.y : p.y,
          hIn:  p.hIn  ? [axis==='h'?-p.hIn[0] :p.hIn[0],  axis==='v'?-p.hIn[1] :p.hIn[1]]  as [number,number] : p.hIn,
          hOut: p.hOut ? [axis==='h'?-p.hOut[0]:p.hOut[0], axis==='v'?-p.hOut[1]:p.hOut[1]] as [number,number] : p.hOut,
        }))
        const bb = pathBounds(pts, (el as PathElement).closed)
        return { ...el, points: pts, x: bb.x, y: bb.y, w: bb.w, h: bb.h } as VectorElement
      }
      const b = elBBox(el)
      return { ...el,
        x: axis === 'h' ? 2*cx - (b.x + b.w) : el.x,
        y: axis === 'v' ? 2*cy - (b.y + b.h) : el.y,
      } as VectorElement
    }) }))
  }, [pushHistory])

  const duplicateSel = useCallback(() => {
    const sel = selectedIdsRef.current
    const els = pageDataRef.current.elements.filter(e => sel.includes(e.id)); if (!els.length) return
    pushHistory()
    const clones = els.map(e => cloneEl(e, 12, 12))
    setPageData(prev => ({ ...prev, elements: [...prev.elements, ...clones.map((c, i) => ({ ...c, zIndex: prev.elements.length + i }))] }))
    setSelectedIds(clones.map(c => c.id))
  }, [pushHistory])

  // ── Symmetry / repeat tools (Illustrator-style) ──────────────────────────────
  const [mirrorDlg, setMirrorDlg]     = useState(false)
  const [mirrorAxis, setMirrorAxis]   = useState<'v' | 'h' | 'angle'>('v')
  const [mirrorAngle, setMirrorAngle] = useState(45)
  const [radialDlg, setRadialDlg]     = useState(false)
  const [radialCount, setRadialCount] = useState(8)
  const [radialRadius, setRadialRadius] = useState(120)
  const [gridDlg, setGridDlg]         = useState(false)
  const [gridRows, setGridRows]       = useState(2)
  const [gridCols, setGridCols]       = useState(3)
  const [gridGapX, setGridGapX]       = useState(24)
  const [gridGapY, setGridGapY]       = useState(24)
  const selLeaves = useCallback(() =>
    pageDataRef.current.elements.filter(e => selectedIdsRef.current.includes(e.id) && e.type !== 'group'), [])

  // Miroir : reflect in place, or reflect a COPY (Illustrator's Copier button).
  const applyMirror = useCallback((copy: boolean) => {
    const els = selLeaves(); if (!els.length) { setMirrorDlg(false); return }
    const bb = selBBox(els)!
    const cx = bb.x + bb.w / 2, cy = bb.y + bb.h / 2
    const deg = mirrorAxis === 'h' ? 0 : mirrorAxis === 'v' ? 90 : mirrorAngle
    pushHistory()
    if (copy) {
      const clones = els.map(e => reflectElement(cloneEl(e), cx, cy, deg))
      setPageData(prev => ({ ...prev, elements: [...prev.elements, ...clones.map((c, i) => ({ ...c, zIndex: prev.elements.length + i } as VectorElement))] }))
      setSelectedIds(clones.map(c => c.id))
    } else {
      const ids = new Set(els.map(e => e.id))
      setPageData(prev => ({ ...prev, elements: prev.elements.map(e => ids.has(e.id) ? reflectElement(e, cx, cy, deg) : e) }))
    }
    setMirrorDlg(false)
  }, [mirrorAxis, mirrorAngle, pushHistory, selLeaves])

  // Wrap originals + generated copies into one group (like Illustrator's repeats).
  const finishRepeat = useCallback((name: string, originals: VectorElement[], copies: VectorElement[]) => {
    const gid = `g-${newId()}`
    const orig = new Set(originals.map(e => e.id))
    setPageData(prev => {
      const group: GroupElement = {
        id: gid, type: 'group', name,
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: Math.max(...originals.map(e => e.zIndex)),
        fill: { type: 'none' }, stroke: null, parentId: null, collapsed: true,
      }
      return { ...prev, elements: [
        ...prev.elements.map(e => orig.has(e.id) ? { ...e, parentId: gid } as VectorElement : e),
        group,
        ...copies.map((c, i) => ({ ...c, parentId: gid, zIndex: prev.elements.length + 1 + i } as VectorElement)),
      ] }
    })
    setSelectedIds([...originals.map(e => e.id), ...copies.map(c => c.id)])
  }, [])

  // Radial repeat: N instances around a centre located `radius` below the
  // selection (radius 0: rotate in place about the selection centre).
  const applyRadial = useCallback(() => {
    const els = selLeaves(); if (!els.length) { setRadialDlg(false); return }
    const bb = selBBox(els)!
    const px = bb.x + bb.w / 2, py = bb.y + bb.h / 2 + radialRadius
    const n = Math.max(2, Math.min(72, Math.round(radialCount)))
    pushHistory()
    const copies: VectorElement[] = []
    for (let k = 1; k < n; k++) for (const e of els) copies.push(rotateElementAround(cloneEl(e), px, py, (k * 360) / n))
    finishRepeat(t('apex_radial_title'), els, copies)
    setRadialDlg(false)
  }, [radialCount, radialRadius, pushHistory, selLeaves, finishRepeat, t])

  // Grid repeat: rows x columns with gaps.
  const applyGrid = useCallback(() => {
    const els = selLeaves(); if (!els.length) { setGridDlg(false); return }
    const bb = selBBox(els)!
    const rows = Math.max(1, Math.min(40, Math.round(gridRows)))
    const cols = Math.max(1, Math.min(40, Math.round(gridCols)))
    pushHistory()
    const copies: VectorElement[] = []
    for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
      if (!r && !c) continue
      const dx = c * (bb.w + gridGapX), dy = r * (bb.h + gridGapY)
      for (const e of els) copies.push(translateEl(cloneEl(e), dx, dy))
    }
    finishRepeat(t('apex_grid_title'), els, copies)
    setGridDlg(false)
  }, [gridRows, gridCols, gridGapX, gridGapY, pushHistory, selLeaves, finishRepeat, t])

  // Mirror repeat (one click): copy reflected across the vertical axis at the right edge.
  const mirrorRepeatSel = useCallback(() => {
    const els = selLeaves(); if (!els.length) return
    const bb = selBBox(els)!
    const axisX = bb.x + bb.w + 12
    pushHistory()
    const copies = els.map(e => reflectElement(cloneEl(e), axisX, bb.y + bb.h / 2, 90))
    finishRepeat(t('apex_mirror_repeat'), els, copies)
  }, [pushHistory, selLeaves, finishRepeat, t])
  return {
    past, pushHistory, undo, redo, clipboard, pasteInPlaceRef, pasteHandledRef, reorder, align, distribute,
    flip, duplicateSel, mirrorDlg, setMirrorDlg, mirrorAxis, setMirrorAxis, mirrorAngle, setMirrorAngle,
    radialDlg, setRadialDlg, radialCount, setRadialCount, radialRadius, setRadialRadius, gridDlg, setGridDlg,
    gridRows, setGridRows, gridCols, setGridCols, gridGapX, setGridGapX, gridGapY, setGridGapY, applyMirror,
    applyRadial, applyGrid, mirrorRepeatSel,
  }
}
