import { useCallback, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { type PathElement, type VectorElement, type PathPoint, type VectorPageData } from '../../../api'
import { useContextMenu, type CtxItem } from '../../../ui'
import { type TFunction } from 'i18next'
import { AnchorType, classifyAnchor, convertAnchor, reflowAuto } from '../pathEdit'
import { AngleStrat, elCornerAngles, hitTest, isContainer, pathBounds, setPathCornerAngle } from '../geometry'
import { toCanvas } from '../render'
import { effLocked, renderLeaves } from '../tree'
import { CanvasState, ShapeEntry, Tool } from '../common'
import { BoolOp, DistortFx, PathfinderOp } from '../pathOps'

export interface UseNodeEditingParams {
  align: (mode: "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom") => void
  canvasRef: RefObject<HTMLCanvasElement | null>
  convertToPath: () => void
  copyForKubuno: () => void
  copySel: () => void
  csRef: RefObject<CanvasState>
  curShape: ShapeEntry
  cutSel: () => void
  deleteSel: () => void
  duplicateSel: () => void
  flip: (axis: "h" | "v") => void
  groupSel: () => void
  joinSel: () => void
  makeClipMask: () => void
  mergeSel: () => void
  nodeSel: number[]
  nodeSelRef: RefObject<number[]>
  openDistort: (fx: DistortFx) => void
  outlineStrokeSel: () => void
  pageData: VectorPageData
  pageDataRef: RefObject<VectorPageData>
  pasteSmart: (inPlace?: boolean) => Promise<void>
  pathfinder: (op: BoolOp) => void
  pathfinderX: (op: PathfinderOp) => void
  pushHistory: () => void
  releaseClipMask: () => void
  reorder: (mode: "front" | "back" | "forward" | "backward") => void
  selectAll: () => void
  selectedIds: string[]
  selectedIdsRef: RefObject<string[]>
  setAngleDlg: Dispatch<SetStateAction<{ srcId: string; ptIndex: number; value: number; strat: AngleStrat; base: PathPoint[]; } | null>>
  setHoverAngle: Dispatch<SetStateAction<{ x: number; y: number; deg: number; a1: number; a2: number; } | null>>
  setNodeSel: Dispatch<SetStateAction<number[]>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  setTool: Dispatch<SetStateAction<Tool>>
  simplifySel: (eps?: number) => void
  smoothSel: () => void
  t: TFunction<"paintsharp", undefined>
  tool: Tool
  toolRef: RefObject<Tool>
  undo: () => void
  ungroupSel: () => void
}

export function useNodeEditing(p: UseNodeEditingParams) {
  const {
    align, canvasRef, convertToPath, copyForKubuno, copySel, csRef, curShape, cutSel, deleteSel, duplicateSel,
    flip, groupSel, joinSel, makeClipMask, mergeSel, nodeSel, nodeSelRef, openDistort, outlineStrokeSel,
    pageData, pageDataRef, pasteSmart, pathfinder, pathfinderX, pushHistory, releaseClipMask, reorder,
    selectAll, selectedIds, selectedIdsRef, setAngleDlg, setHoverAngle, setNodeSel, setPageData,
    setSelectedIds, setTool, simplifySel, smoothSel, t, tool, toolRef, undo, ungroupSel,
  } = p


  // ── Delete the selected node (direct-selection tool) ─────────────────────────
  const deleteNode = useCallback(() => {
    const sel = selectedIdsRef.current
    const idxs = nodeSelRef.current
    if (sel.length !== 1 || !idxs.length) return
    const drop = new Set(idxs)
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.flatMap(el => {
      if (el.id !== sel[0] || el.type !== 'path') return [el]
      const filtered = (el as PathElement).points.filter((_, i) => !drop.has(i))
      if (filtered.length < 2) return []   // path collapsed → drop it
      const pts = reflowAuto(filtered, (el as PathElement).closed)
      const bb = pathBounds(pts, (el as PathElement).closed)
      return [{ ...el, points: pts, x: bb.x, y: bb.y, w: bb.w, h: bb.h } as VectorElement]
    }) }))
    setNodeSel([])
  }, [pushHistory])

  // ── Node-type conversion (direct-selection contextual toolbar) ───────────────
  // Applies to exactly the SELECTED anchor(s) - never the whole path. Handles
  // change the true curve extent → rebase the bbox.
  const setAnchorType = useCallback((type: AnchorType) => {
    const sel = selectedIdsRef.current
    const idxs = nodeSelRef.current
    if (sel.length !== 1 || !idxs.length) return
    const el = pageDataRef.current.elements.find(e => e.id === sel[0])
    if (!el || el.type !== 'path') return
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => {
      if (e.id !== el.id || e.type !== 'path') return e
      let pe = e as PathElement
      for (const i of idxs) pe = convertAnchor(pe, i, type)
      const bb = pathBounds(pe.points, pe.closed)
      return { ...pe, x: bb.x, y: bb.y, w: bb.w, h: bb.h }
    }) }))
  }, [pushHistory])

  // Live node type shared by ALL selected anchors (for toolbar highlighting) -
  // null when the selection mixes types or nothing is selected.
  const activeAnchorType: AnchorType | null = (() => {
    if (tool !== 'node' || selectedIds.length !== 1 || !nodeSel.length) return null
    const el = pageData.elements.find(e => e.id === selectedIds[0])
    if (!el || el.type !== 'path') return null
    const types = nodeSel.map(i => classifyAnchor(el as PathElement, i))
    return types.every(t => t === types[0]) ? types[0] : null
  })()

  // Current-tool name for the persistent options bar (strips the "(X)" shortcut).
  const optToolLabel = (() => {
    const map: Record<string, string> = {
      select: 'apex_tool_select', node: 'apex_tool_node', pen: 'apex_tool_pen',
      pencil: 'apex_tool_pencil', brush: 'apex_tool_brush', text: 'apex_tool_text',
      rect: 'apex_rectangle', ellipse: 'apex_ellipse', line: 'apex_tool_line',
      hand: 'apex_tool_hand', eyedropper: 'apex_tool_eyedropper', zoom: 'apex_tool_zoom',
      rotateview: 'apex_tool_rotate_view',
    }
    const key = tool === 'shape' ? curShape.nameKey : map[tool]
    return key ? String(t(key)).replace(/\s*\([^)]*\)\s*$/, '') : ''
  })()

  // Double-click a path with the select tool → jump straight into node editing.
  // Nearest editable path corner to a canvas point among `cands` (and their symmetry
  // clones), within grab range. Returns the SOURCE path id + vertex index + current angle.
  const cornerNear = useCallback((pt: { x: number; y: number }, zoom: number, cands: (VectorElement | undefined)[]) => {
    const pd = pageDataRef.current
    const thr = 16 / zoom
    let best = thr, found: { srcId: string; ptIndex: number; deg: number } | null = null
    const targets: VectorElement[] = []
    for (const el of cands) {
      if (!el || isContainer(el) || el.type !== 'path') continue
      targets.push(el)
      for (const c of pd.elements) if (c.symOf === el.id && c.type === 'path') targets.push(c)
    }
    for (const el of targets) {
      for (const cn of elCornerAngles(el)) {
        if (cn.ptIndex < 0) continue
        const d = Math.hypot(pt.x - cn.x, pt.y - cn.y)
        if (d < best) { best = d; found = { srcId: el.symOf ?? el.id, ptIndex: cn.ptIndex, deg: cn.deg } }
      }
    }
    return found
  }, [])
  // Live-apply a new interior angle to a source path corner (used by the dialog).
  // Always rebuilds from the ORIGINAL points captured at open time, so changing the
  // slider OR the absorption strategy re-derives cleanly (never compounds).
  const applyCornerAngle = useCallback((srcId: string, ptIndex: number, deg: number, strat: AngleStrat, base: PathPoint[]) => {
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      if (el.id !== srcId || el.type !== 'path') return el
      const pe = el as PathElement
      const pts = setPathCornerAngle({ ...pe, points: base }, ptIndex, deg, strat)
      const bb = pathBounds(pts, pe.closed)
      return { ...pe, points: pts, x: bb.x, y: bb.y, w: bb.w, h: bb.h } as VectorElement
    }) }))
  }, [])
  const openAngleDialog = useCallback((c: { srcId: string; ptIndex: number; deg: number }) => {
    const src = pageDataRef.current.elements.find(x => x.id === c.srcId)
    if (!src || src.type !== 'path') return
    pushHistory()   // one undo step covers the whole edit; Cancel pops it back
    setHoverAngle(null)
    setAngleDlg({ srcId: c.srcId, ptIndex: c.ptIndex, value: Math.round(c.deg * 10) / 10, strat: 'out', base: (src as PathElement).points })
  }, [pushHistory])

  const onCanvasDoubleClick = useCallback((e: React.MouseEvent) => {
    if (toolRef.current !== 'select') return
    const canvas = canvasRef.current; if (!canvas) return
    const pt = toCanvas(e, canvas.getBoundingClientRect(), csRef.current)
    const pd = pageDataRef.current
    // Double-clicking a corner of a SELECTED path opens the angle editor.
    const corner = cornerNear(pt, csRef.current.zoom, selectedIdsRef.current.map(id => pd.elements.find(x => x.id === id)))
    if (corner) { openAngleDialog(corner); return }
    const sorted = renderLeaves(pd.elements).map(o => o.el).reverse()
    const hit = sorted.find(el => !effLocked(pd.elements, el) && hitTest(el, pt.x, pt.y, csRef.current.zoom))
    if (hit && hit.type === 'path') {
      setSelectedIds([hit.id])
      setNodeSel([])
      setTool('node')
      return
    }
    // Double-clicking a symmetry clone enters node editing on its SOURCE (clones are
    // locked, so the plain hit-test above skips them); the source's mesh - and every
    // clone's mesh - then becomes editable.
    const cloneHit = sorted.find(el => el.symOf && el.type === 'path' && el.visible && hitTest(el, pt.x, pt.y, csRef.current.zoom))
    if (cloneHit && cloneHit.symOf) {
      const src = pd.elements.find(x => x.id === cloneHit.symOf)
      if (src && src.type === 'path') { setSelectedIds([src.id]); setNodeSel([]); setTool('node') }
    }
  }, [cornerNear, openAngleDialog])

  // ── Right-click context menu ───────────────────────────────────────────────
  const ctx = useContextMenu()
  const onCanvasContextMenu = useCallback((e: React.MouseEvent) => {
    const canvas = canvasRef.current; if (!canvas) return
    const pt = toCanvas(e, canvas.getBoundingClientRect(), csRef.current)
    const sorted = [...pageDataRef.current.elements].sort((a, b) => b.zIndex - a.zIndex)
    const hit = sorted.find(el => el.visible && !el.locked && hitTest(el, pt.x, pt.y, csRef.current.zoom))
    if (hit) {
      if (!selectedIdsRef.current.includes(hit.id)) setSelectedIds([hit.id])
      const multi = selectedIdsRef.current.length > 1
      // A right-click landing on a path vertex offers "Edit angle…" first.
      const corner = hit.type === 'path' ? cornerNear(pt, csRef.current.zoom, [hit]) : null
      const items: CtxItem[] = [
        ...(corner ? [{ label: t('apex_edit_angle'), onClick: () => openAngleDialog(corner) } as CtxItem, 'sep' as CtxItem] : []),
        { label: t('menu_undo'),       onClick: undo },
        'sep',
        { label: t('apex_ctx_cut'),    onClick: cutSel,       shortcut: 'Ctrl+X' },
        { label: t('apex_ctx_copy'),   onClick: copySel,      shortcut: 'Ctrl+C' },
        { label: t('apex_copy_kubuno', { defaultValue: 'Copier pour Kubuno' }), onClick: copyForKubuno },
        { label: t('apex_ctx_paste'),  onClick: () => { void pasteSmart() }, shortcut: 'Ctrl+V' },
        { label: t('apex_duplicate'),  onClick: duplicateSel, shortcut: 'Ctrl+D' },
        'sep',
        { label: t('apex_bring_front'),onClick: () => reorder('front'), shortcut: 'Ctrl+Shift+]' },
        { label: t('apex_send_back'),  onClick: () => reorder('back'),  shortcut: 'Ctrl+Shift+[' },
        'sep',
        { label: t('apex_flip_h'),     onClick: () => flip('h') },
        { label: t('apex_flip_v'),     onClick: () => flip('v') },
        'sep',
        ...(multi ? [{ label: t('apex_group'), onClick: groupSel, shortcut: 'Ctrl+G' } as CtxItem] : []),
        ...(hit.parentId != null ? [{ label: t('apex_ungroup'), onClick: ungroupSel, shortcut: 'Ctrl+Shift+G' } as CtxItem] : []),
        ...(multi ? [{ label: t('apex_clip_make'), onClick: makeClipMask, shortcut: 'Ctrl+7' } as CtxItem] : []),
        ...(hit.parentId != null ? [{ label: t('apex_clip_release'), onClick: releaseClipMask, shortcut: 'Ctrl+Alt+7' } as CtxItem] : []),
        ...(hit.type === 'rect' || hit.type === 'ellipse' || (hit.type === 'path' && (hit as PathElement).shape)
          ? [{ label: t('apex_convert_to_path'), onClick: convertToPath } as CtxItem] : []),
        ...(multi ? [{ label: t('apex_merge'), onClick: mergeSel } as CtxItem] : []),
        ...(multi ? [
          'sep' as CtxItem,
          { label: t('apex_pf_union'),     onClick: () => pathfinder('union') } as CtxItem,
          { label: t('apex_pf_subtract'),  onClick: () => pathfinder('subtract') } as CtxItem,
          { label: t('apex_pf_intersect'), onClick: () => pathfinder('intersect') } as CtxItem,
          { label: t('apex_pf_exclude'),   onClick: () => pathfinder('exclude') } as CtxItem,
          { label: t('apex_pfx_divide'),   onClick: () => pathfinderX('divide') } as CtxItem,
          { label: t('apex_pfx_trim'),     onClick: () => pathfinderX('trim') } as CtxItem,
          { label: t('apex_pfx_merge'),    onClick: () => pathfinderX('merge') } as CtxItem,
          { label: t('apex_pfx_crop'),     onClick: () => pathfinderX('crop') } as CtxItem,
          { label: t('apex_pfx_minusback'),onClick: () => pathfinderX('minusback') } as CtxItem,
        ] : []),
        ...(multi ? [{ label: t('apex_join'), onClick: joinSel, shortcut: 'Ctrl+J' } as CtxItem] : []),
        ...(!multi && hit.type === 'path' ? [
          'sep' as CtxItem,
          { label: t('apex_path_simplify'), onClick: () => simplifySel() } as CtxItem,
          { label: t('apex_path_smooth'),   onClick: smoothSel } as CtxItem,
        ] : []),
        ...(!multi && hit.stroke && hit.stroke.width > 0
          ? [{ label: t('apex_path_outline'), onClick: outlineStrokeSel } as CtxItem] : []),
        ...(!multi && hit.type !== 'text' && hit.type !== 'image' && !isContainer(hit) ? [
          'sep' as CtxItem,
          { label: t('apex_fx_twist'),   onClick: () => openDistort('twist') } as CtxItem,
          { label: t('apex_fx_pucker'),  onClick: () => openDistort('pucker') } as CtxItem,
          { label: t('apex_fx_roughen'), onClick: () => openDistort('roughen') } as CtxItem,
          { label: t('apex_fx_zigzag'),  onClick: () => openDistort('zigzag') } as CtxItem,
        ] : []),
        ...(multi ? [
          'sep' as CtxItem,
          { label: t('apex_align_left'),    onClick: () => align('left') } as CtxItem,
          { label: t('apex_align_center_h'),onClick: () => align('hcenter') } as CtxItem,
        ] : []),
        'sep',
        { label: t('apex_delete_element'), onClick: deleteSel, danger: true, shortcut: 'Suppr' },
      ]
      ctx.open(e, items)
    } else {
      ctx.open(e, [
        { label: t('apex_ctx_paste'), onClick: () => { void pasteSmart() }, shortcut: 'Ctrl+V' },
        { label: t('apex_ctx_select_all'), onClick: selectAll, shortcut: 'Ctrl+A' },
      ])
    }
  }, [ctx, t, undo, cutSel, copySel, copyForKubuno, pasteSmart, duplicateSel, reorder, flip, align, deleteSel, selectAll, groupSel, ungroupSel, convertToPath, mergeSel, pathfinder, pathfinderX, joinSel, simplifySel, smoothSel, outlineStrokeSel, openDistort, cornerNear, openAngleDialog])
  return {
    deleteNode, setAnchorType, activeAnchorType, optToolLabel, applyCornerAngle, onCanvasDoubleClick, ctx,
    onCanvasContextMenu,
  }
}
