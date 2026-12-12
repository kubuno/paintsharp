import { useState, useRef, useEffect, useCallback, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type PathPoint, type SymmetryElement, type VectorElement, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { AngleStrat, genContainerClones, isContainer, selBBox } from '../geometry'
import { DistortFx } from '../pathOps'
import { newId } from '../common'

export interface UseSymmetryParams {
  pageData: VectorPageData
  pageDataRef: RefObject<VectorPageData>
  pushHistory: () => void
  selectedIdsRef: RefObject<string[]>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function useSymmetry(p: UseSymmetryParams) {
  const {
    pageData, pageDataRef, pushHistory, selectedIdsRef, setPageData, setSelectedIds, t,
  } = p


  // ── SYMMETRY CONTAINER (a layer-dock object that reflects its children) ───────
  // Drawing mode: new strokes drop into a live symmetry container. Its CENTRE is a
  // movable on-canvas handle; radial count is free (2-72).
  const [symLive, setSymLive]   = useState<'off' | 'v' | 'h' | 'vh' | 'radial'>(() =>
    (localStorage.getItem('apex:sym') as 'off' | 'v' | 'h' | 'vh' | 'radial') ?? 'off')
  const [symCount, setSymCount] = useState(() => Number(localStorage.getItem('apex:symCount')) || 6)
  const [symCenter, setSymCenter] = useState<{ x: number; y: number } | null>(null)   // drawing-mode centre (null = artboard centre)
  // When a symmetry CLONE is clicked, its source is selected but the selection box is
  // drawn on the clicked clone; this holds that clone's id (source stays in selectedIds).
  const [symBoxClone, setSymBoxClone] = useState<string | null>(null)
  const symBoxCloneRef = useRef(symBoxClone); useEffect(() => { symBoxCloneRef.current = symBoxClone }, [symBoxClone])
  // Hovered corner of a selected object → live interior-angle readout (world pos + deg).
  const [hoverAngle, setHoverAngle] = useState<{ x: number; y: number; deg: number; a1: number; a2: number } | null>(null)
  const hoverAngleRef = useRef(hoverAngle); useEffect(() => { hoverAngleRef.current = hoverAngle }, [hoverAngle])
  // Corner-angle editor dialog (double-click / context menu on a vertex). `srcId` is the
  // SOURCE path (symmetry clones are edited through their source; the reconciler follows).
  const [angleDlg, setAngleDlg] = useState<{ srcId: string; ptIndex: number; value: number; strat: AngleStrat; base: PathPoint[] } | null>(null)
  const [distortDlg, setDistortDlg] = useState<{ fx: DistortFx; amount: number; detail: number } | null>(null)
  const [symDlg, setSymDlg] = useState(false)
  const symRef = useRef({ mode: symLive, count: symCount })
  const drawSymRef = useRef<string | null>(null)   // active drawing-mode container id
  useEffect(() => {
    symRef.current = { mode: symLive, count: symCount }
    localStorage.setItem('apex:sym', symLive); localStorage.setItem('apex:symCount', String(symCount))
    drawSymRef.current = null   // mode change starts a fresh drawing container
  }, [symLive, symCount])
  const symCenterRef = useRef(symCenter); useEffect(() => { symCenterRef.current = symCenter }, [symCenter])
  const getSymCenter = useCallback(() => {
    if (symCenterRef.current) return symCenterRef.current
    const ab = pageDataRef.current.artboards[0]
    return ab ? { x: ab.x + ab.width / 2, y: ab.y + ab.height / 2 } : { x: 0, y: 0 }
  }, [])
  const mkSymContainer = useCallback((mode: 'v' | 'h' | 'vh' | 'radial', count: number, cx: number, cy: number, zIndex: number, parentId: string | null): SymmetryElement => ({
    id: `sym-${newId()}`, type: 'symmetry', name: t('apex_symmetry_obj'),
    x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
    opacity: 100, zIndex, fill: { type: 'none' }, stroke: null, parentId, collapsed: false,
    symMode: mode, symCount: count, cx, cy,
  }), [t])
  // Nearest ancestor symmetry container of an element (self included).
  const ancestorSym = useCallback((els: VectorElement[], el: VectorElement): SymmetryElement | null => {
    let cur: VectorElement | undefined = el
    const seen = new Set<string>()
    while (cur) {
      if (cur.type === 'symmetry') return cur as SymmetryElement
      if (!cur.parentId || seen.has(cur.parentId)) break
      seen.add(cur.parentId); cur = els.find(e => e.id === cur!.parentId)
    }
    return null
  }, [])
  // The symmetry centre currently shown/draggable: the selected container(s) (or
  // the container(s) of the selected children), else the drawing-mode centre.
  const activeSymContext = useCallback((): { cx: number; cy: number; targets: string[] } | null => {
    const els = pageDataRef.current.elements
    const conts = new Map<string, SymmetryElement>()
    for (const id of selectedIdsRef.current) {
      const el = els.find(e => e.id === id); if (!el) continue
      const c = ancestorSym(els, el); if (c) conts.set(c.id, c)
    }
    if (conts.size) { const c = [...conts.values()][0]; return { cx: c.cx, cy: c.cy, targets: [...conts.keys()] } }
    if (symRef.current.mode !== 'off') { const c = getSymCenter(); return { cx: c.x, cy: c.y, targets: [] } }
    return null
  }, [getSymCenter, ancestorSym])
  // Drawing mode: give a freshly committed element (id) its symmetry parent,
  // creating/reusing the drawing container. Runs inside the same setPageData.
  const placeInDrawSym = useCallback((prev: VectorPageData, elId: string): VectorPageData => {
    const { mode, count } = symRef.current
    if (mode === 'off') return prev
    let contId = drawSymRef.current
    let els = prev.elements
    if (!contId || !els.some(e => e.id === contId && e.type === 'symmetry')) {
      const c = getSymCenter()
      const cont = mkSymContainer(mode, count, c.x, c.y, els.length, null)
      contId = cont.id; drawSymRef.current = contId
      els = [...els, cont]
    }
    return { ...prev, elements: els.map(e => e.id === elId ? { ...e, parentId: contId } as VectorElement : e) }
  }, [getSymCenter, mkSymContainer])
  // Wrap the selection into a NEW symmetry container (Objet menu / layer action).
  const createSymmetry = useCallback((mode: 'v' | 'h' | 'vh' | 'radial', count: number) => {
    const els = pageDataRef.current.elements
    const sel = els.filter(e => selectedIdsRef.current.includes(e.id) && !e.symOf && e.type !== 'symmetry')
    if (!sel.length) return
    const bb = selBBox(sel.filter(e => !isContainer(e)))
    const c = getSymCenter()
    const cx = bb ? bb.x + bb.w / 2 : c.x, cy = bb ? bb.y + bb.h / 2 : c.y
    // Inherit the shared parent when the whole selection lives in one container.
    const parents = new Set(sel.map(e => e.parentId ?? null))
    const parentId = parents.size === 1 ? [...parents][0] : null
    pushHistory()
    const cont = mkSymContainer(mode, count, cx, cy, Math.max(...sel.map(e => e.zIndex)), parentId)
    const ids = new Set(sel.map(e => e.id))
    setPageData(prev => ({ ...prev, elements: [
      ...prev.elements.map(e => ids.has(e.id) ? { ...e, parentId: cont.id } as VectorElement : e), cont,
    ] }))
    setSelectedIds([cont.id])
  }, [getSymCenter, mkSymContainer, pushHistory])
  // Patch a symmetry container's parameters (mode / count / centre).
  const updateSym = useCallback((id: string, patch: Partial<SymmetryElement>) => {
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === id && e.type === 'symmetry' ? { ...e, ...patch } as VectorElement : e) }))
  }, [pushHistory])
  // Release a symmetry container: freeze its clones into normal editable objects
  // and dissolve the container (its sources move up to its parent).
  const releaseSym = useCallback((ids?: string[]) => {
    const els = pageDataRef.current.elements
    const targets = (ids ?? selectedIdsRef.current).map(id => els.find(e => e.id === id))
      .filter((e): e is SymmetryElement => !!e && e.type === 'symmetry')
    if (!targets.length) return
    const contIds = new Set(targets.map(c => c.id))
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.flatMap(e => {
      if (contIds.has(e.id)) return []   // drop the container
      if (e.parentId && contIds.has(e.parentId)) {
        const parent = prev.elements.find(p => p.id === e.parentId)!.parentId ?? null
        if (e.symOf) { const c = structuredClone(e); delete c.symOf; delete c.symIdx; c.locked = false; c.id = newId(); c.parentId = parent; return [c as VectorElement] }
        return [{ ...e, parentId: parent } as VectorElement]
      }
      return [e]
    }) }))
  }, [pushHistory])
  // Reconciliation: derived clones are a pure function of their container + source
  // children - rebuild whenever the document changes (moves, node edits, restyles,
  // undo…) and drop orphans. Idempotent: no state update when already in sync.
  useEffect(() => {
    const els = pageData.elements
    const containers = els.filter((e): e is SymmetryElement => e.type === 'symmetry')
    const existing = els.filter(e => e.symOf)
    if (!containers.length && !existing.length) return
    const expected: VectorElement[] = []
    for (const cont of containers) expected.push(...genContainerClones(els, cont))
    const exById = new Map(existing.map(e => [e.id, e]))
    // A clone's depth must MIRROR its source's: track the source's current zIndex so
    // reordering sources (bring-to-front…) keeps the pattern's stacking symmetric.
    const srcZ = new Map(els.filter(e => !e.symOf).map(e => [e.id, e.zIndex]))
    const adjusted = expected.map(c => ({ ...c, zIndex: srcZ.get(c.symOf!) ?? exById.get(c.id)?.zIndex ?? c.zIndex }))
    const same = existing.length === adjusted.length
      && adjusted.every(c => { const ex = exById.get(c.id); return ex && JSON.stringify(ex) === JSON.stringify(c) })
    if (same) return
    setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => !e.symOf), ...adjusted] }))
  }, [pageData])
  return {
    symLive, setSymLive, symCount, setSymCount, symCenter, setSymCenter, symBoxClone, setSymBoxClone,
    symBoxCloneRef, hoverAngle, setHoverAngle, hoverAngleRef, angleDlg, setAngleDlg, distortDlg,
    setDistortDlg, symDlg, setSymDlg, symRef, activeSymContext, placeInDrawSym, createSymmetry, updateSym,
    releaseSym,
  }
}
