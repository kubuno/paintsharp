import { useCallback, useRef, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type PathElement, type VectorElement, type PathPoint, type GroupElement, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { toPathElement } from '../pathEdit'
import { isContainer, pathBounds } from '../geometry'
import { descendantLeaves, pruneEmptyGroups } from '../tree'
import { VertexTag, bakeRotation } from '../curveFit'
import { newId } from '../common'
import { BoolOp, DistortFx, PathfinderOp, booleanCombine, distortElement, offsetPath, outlineStroke, pathFromMulti, pathfinderMulti, simplifyPath, smoothPath } from '../pathOps'

export interface UsePathOperationsParams {
  nodeSelRef: RefObject<number[]>
  pageDataRef: RefObject<VectorPageData>
  pushHistory: () => void
  selectedIdsRef: RefObject<string[]>
  setDistortDlg: Dispatch<SetStateAction<{ fx: DistortFx; amount: number; detail: number; } | null>>
  setNodeSel: Dispatch<SetStateAction<number[]>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function usePathOperations(p: UsePathOperationsParams) {
  const {
    nodeSelRef, pageDataRef, pushHistory, selectedIdsRef, setDistortDlg, setNodeSel, setPageData,
    setSelectedIds, t,
  } = p


  // ── Convert shape(s) to editable path ────────────────────────────────────────
  const convertToPath = useCallback(() => {
    const sel = selectedIdsRef.current
    if (!sel.length) return
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      if (!sel.includes(el.id)) return el
      // Rectangle / ellipse: convert to an editable Bézier path.
      if (el.type === 'rect' || el.type === 'ellipse') return toPathElement(el)
      // Polygon / star (parametric path): detach the parametric nature
      // to make it a free vector object, fully editable with the pen.
      if (el.type === 'path' && (el as PathElement).shape) {
        const { shape: _s, sides: _si, spikes: _sp, innerRatio: _ir, params: _pa, ...rest } = el as PathElement
        void _s; void _si; void _sp; void _ir; void _pa
        return { ...rest, type: 'path' } as VectorElement
      }
      return el
    }) }))
  }, [pushHistory])

  // ── Merge the selected objects into a single compound path ─────────────
  // Converts each object to a path, then concatenates the sub-paths (`move`
  // marker) into a single free PathElement - fully editable with the pen.
  const mergeSel = useCallback(() => {
    const sel = selectedIdsRef.current
    const els = pageDataRef.current.elements
    // Expand selected groups into their leaves, keep canvas stacking order.
    const seen = new Set<string>()
    const chosen: VectorElement[] = []
    for (const e of els) {
      if (!sel.includes(e.id)) continue
      const leaves = isContainer(e) ? descendantLeaves(els, e.id) : [e]
      for (const leaf of leaves) {
        if (leaf.type === 'text' || isContainer(leaf) || leaf.symOf || seen.has(leaf.id)) continue
        seen.add(leaf.id); chosen.push(leaf)
      }
    }
    chosen.sort((a, b) => a.zIndex - b.zIndex)
    if (chosen.length < 2) return
    pushHistory()
    const allPts: PathPoint[] = []
    let anyClosed = false
    for (const el of chosen) {
      const pe = el.type === 'path' ? (el as PathElement) : toPathElement(el)
      if (pe.closed) anyClosed = true
      // Bake the element's own rotation into the merged geometry (positions AND
      // handle vectors) so the result matches exactly what was on screen.
      const a = ((el.rotation ?? 0) * Math.PI) / 180
      const c = Math.cos(a), s = Math.sin(a)
      const rotVec = (v?: [number, number]): [number, number] | undefined =>
        v && el.rotation ? [c * v[0] - s * v[1], s * v[0] + c * v[1]] : v
      pe.points.forEach((p, i) => {
        const [bx, by] = bakeRotation(el, p.x, p.y)
        allPts.push({
          x: bx, y: by,
          hIn: rotVec(p.hIn), hOut: rotVec(p.hOut),
          // First point of each merged object starts a new subpath; INNER `move`
          // markers of already-compound sources are preserved (they used to be lost).
          move: allPts.length > 0 && (i === 0 || p.move) ? true : undefined,
        })
      })
    }
    const mb = pathBounds(allPts, anyClosed)
    const base = chosen[0]
    const merged = {
      ...base, id: newId(), type: 'path', name: t('apex_merged_path'),
      points: allPts, closed: anyClosed, rotation: 0,
      x: mb.x, y: mb.y, w: mb.w, h: mb.h,
      shape: undefined, sides: undefined, spikes: undefined, innerRatio: undefined,
      groupId: undefined, parentId: base.parentId ?? null,
      zIndex: Math.max(...chosen.map(c => c.zIndex)),
    } as PathElement
    const keptIds = new Set(chosen.map(c => c.id))
    setPageData(prev => ({ ...prev, elements: pruneEmptyGroups([...prev.elements.filter(e => !keptIds.has(e.id)), merged]) }))
    setSelectedIds([merged.id])
    setNodeSel([])
  }, [pushHistory, t])

  // ── Pathfinder: boolean operations on the selected objects ──────────
  const pathfinder = useCallback((op: BoolOp) => {
    const sel = selectedIdsRef.current
    const chosen = pageDataRef.current.elements
      .filter(e => sel.includes(e.id) && e.type !== 'text' && e.type !== 'group' && e.type !== 'image')
      .sort((a, b) => a.zIndex - b.zIndex)   // bottom → top (subtract = bottom minus rest)
    if (chosen.length < 2) return
    // Vertex-tag map: lets the refit place corners EXACTLY (intersections + true
    // input corners) instead of guessing from angles on the flattened polygon.
    const tags = new Map<string, VertexTag>()
    const multi = booleanCombine(chosen, op, tags)
    if (!multi || !multi.length) return
    const top = chosen[chosen.length - 1]   // inherit appearance from the top object
    const name = t(`apex_pf_${op}` as 'apex_pf_union')
    const result = pathFromMulti(multi, top, name, tags)
    if (!result) return
    pushHistory()
    const keptIds = new Set(chosen.map(c => c.id))
    setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => !keptIds.has(e.id)), result] }))
    setSelectedIds([result.id])
    setNodeSel([])
  }, [pushHistory, t])

  // Extended pathfinder (Divide/Trim/Merge/Crop/Minus Back) → possibly many faces,
  // wrapped in a group (single face stays flat).
  const pathfinderX = useCallback((op: PathfinderOp) => {
    const sel = selectedIdsRef.current
    const chosen = pageDataRef.current.elements
      .filter(e => sel.includes(e.id) && e.type !== 'text' && e.type !== 'group' && e.type !== 'image')
      .sort((a, b) => a.zIndex - b.zIndex)
    if (chosen.length < 2) return
    const results = pathfinderMulti(chosen, op).map(f => pathFromMulti(f.multi, f.base, f.base.name)).filter(Boolean) as PathElement[]
    if (!results.length) return
    pushHistory()
    const keptIds = new Set(chosen.map(c => c.id))
    const baseZ = Math.min(...chosen.map(c => c.zIndex))
    const parents = new Set(chosen.map(c => c.parentId ?? null))
    const parentId = parents.size === 1 ? [...parents][0] : null
    if (results.length === 1) {
      const r = results[0]; r.zIndex = baseZ; r.parentId = parentId ?? undefined
      setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => !keptIds.has(e.id)), r] }))
      setSelectedIds([r.id])
    } else {
      const gid = `g-${newId()}`
      const group: GroupElement = {
        id: gid, type: 'group', name: t(`apex_pfx_${op}` as 'apex_pfx_divide'),
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: baseZ, fill: { type: 'none' }, stroke: null, parentId, collapsed: false,
      }
      results.forEach((r, i) => { r.parentId = gid; r.zIndex = baseZ + i })
      setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => !keptIds.has(e.id)), group, ...results] }))
      setSelectedIds([gid])
    }
    setNodeSel([])
  }, [pushHistory, t])

  // Join (Ctrl+J): close a single open path, or stitch two open paths at their
  // nearest endpoints. Reversing a path swaps each point's in/out handles.
  const joinSel = useCallback(() => {
    const sel = selectedIdsRef.current
    const pd = pageDataRef.current
    const paths = pd.elements.filter(e => sel.includes(e.id) && e.type === 'path') as PathElement[]
    if (paths.length === 1) {
      const p = paths[0]
      if (p.closed || p.points.length < 2) return
      pushHistory()
      setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === p.id ? { ...(e as PathElement), closed: true } : e) }))
      return
    }
    if (paths.length !== 2) return
    const [a, b] = paths
    if (a.closed || b.closed) return
    const rev = (arr: PathPoint[]) => arr.slice().reverse().map(pt => ({ ...pt, hIn: pt.hOut, hOut: pt.hIn }))
    const d = (p: PathPoint, q: PathPoint) => Math.hypot(p.x - q.x, p.y - q.y)
    const aF = a.points[0], aL = a.points[a.points.length - 1], bF = b.points[0], bL = b.points[b.points.length - 1]
    const combo = [
      { d: d(aL, bF), A: a.points, B: b.points },
      { d: d(aL, bL), A: a.points, B: rev(b.points) },
      { d: d(aF, bF), A: rev(a.points), B: b.points },
      { d: d(aF, bL), A: rev(a.points), B: rev(b.points) },
    ].sort((x, y) => x.d - y.d)[0]
    const points: PathPoint[] = [...combo.A.map(p => ({ ...p, move: undefined })), ...combo.B.map((p, i) => ({ ...p, move: i === 0 ? undefined : p.move }))]
    const bb = pathBounds(points, false)
    const merged: PathElement = { ...a, id: newId(), points, closed: false, x: bb.x, y: bb.y, w: bb.w || 1, h: bb.h || 1 }
    pushHistory()
    const ids = new Set([a.id, b.id])
    setPageData(prev => ({ ...prev, elements: [...prev.elements.filter(e => !ids.has(e.id)), merged] }))
    setSelectedIds([merged.id])
  }, [pushHistory])

  // ── Distort effects (Twist / Pucker&Bloat / Roughen / ZigZag) ────────────────
  const distortBaseRef = useRef<VectorElement | null>(null)
  const applyDistort = useCallback((fx: DistortFx, amount: number, detail: number) => {
    const base = distortBaseRef.current
    if (!base) return
    const preview = distortElement(base, fx, amount, detail)
    if (!preview) return
    preview.id = base.id; preview.zIndex = base.zIndex; preview.parentId = base.parentId
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === base.id ? preview : e) }))
  }, [])
  const openDistort = useCallback((fx: DistortFx) => {
    const sel = selectedIdsRef.current
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (sel.length !== 1 || !el || el.type === 'text' || el.type === 'image' || isContainer(el)) return
    pushHistory()
    distortBaseRef.current = el
    const amt = fx === 'twist' ? 30 : fx === 'pucker' ? 30 : 20
    setDistortDlg({ fx, amount: amt, detail: 4 })
    applyDistort(fx, amt, 4)
  }, [pushHistory, applyDistort])

  // Average (Ctrl+Alt+J): collapse the selected anchors onto their centroid.
  const averageNodes = useCallback(() => {
    const sel = selectedIdsRef.current
    const idxs = nodeSelRef.current
    if (sel.length !== 1 || idxs.length < 2) return
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (!el || el.type !== 'path') return
    const pe = el as PathElement
    const cx = idxs.reduce((s, i) => s + pe.points[i].x, 0) / idxs.length
    const cy = idxs.reduce((s, i) => s + pe.points[i].y, 0) / idxs.length
    pushHistory()
    const np = pe.points.map((p, i) => idxs.includes(i) ? { ...p, x: cx, y: cy } : p)
    const bb = pathBounds(np, pe.closed)
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === pe.id ? { ...pe, points: np, x: bb.x, y: bb.y, w: bb.w, h: bb.h } as VectorElement : e) }))
  }, [pushHistory])

  // ── Path operations (single object) ─────────────────────────────────────
  const simplifySel = useCallback((eps = 2) => {
    const sel = selectedIdsRef.current
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (sel.length !== 1 || !el || el.type !== 'path') return
    pushHistory()
    const simplified = simplifyPath(el as PathElement, eps)
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === el.id ? simplified : e) }))
  }, [pushHistory])

  const smoothSel = useCallback(() => {
    const sel = selectedIdsRef.current
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (sel.length !== 1 || !el || el.type !== 'path') return
    pushHistory()
    const smoothed = smoothPath(el as PathElement)
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === el.id ? smoothed : e) }))
  }, [pushHistory])

  const outlineStrokeSel = useCallback(() => {
    const sel = selectedIdsRef.current
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (sel.length !== 1 || !el || !el.stroke || el.stroke.width <= 0) return
    const multi = outlineStroke(el)
    if (!multi || !multi.length) return
    // The vectorised outline takes the stroke colour, with no stroke of its own.
    const base = { ...el, fill: { type: 'solid' as const, color: el.stroke.color, opacity: el.stroke.opacity }, stroke: null }
    const result = pathFromMulti(multi, base, t('apex_path_outline'))
    if (!result) return
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === el.id ? result : e) }))
    setSelectedIds([result.id])
  }, [pushHistory, t])

  const offsetSel = useCallback((d: number) => {
    const sel = selectedIdsRef.current
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (sel.length !== 1 || !el || el.type === 'text' || d === 0) return
    const multi = offsetPath(el, d)
    if (!multi || !multi.length) return
    const result = pathFromMulti(multi, el, el.name)
    if (!result) return
    pushHistory()
    result.zIndex = el.zIndex
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === el.id ? result : e) }))
    setSelectedIds([result.id])
  }, [pushHistory])
  return {
    convertToPath, mergeSel, pathfinder, pathfinderX, joinSel, distortBaseRef, applyDistort, openDistort,
    averageNodes, simplifySel, smoothSel, outlineStrokeSel, offsetSel,
  }
}
