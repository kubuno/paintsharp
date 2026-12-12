import { useCallback, type RefObject, type Dispatch, type SetStateAction } from 'react'
import { copyKubunoData } from '../../../kubunoData'
import { vectorsEnvelope } from '../../ApexVectorsCard'
import { type VectorElement, type GroupElement, type VectorPageData } from '../../../api'
import { type TFunction } from 'i18next'
import { cloneEl, translateEl } from '../pathEdit'
import { elBBox, isContainer, selBBox } from '../geometry'
import { descendantIds, descendantLeaves, effHidden, effLocked, moveElement, pruneEmptyGroups } from '../tree'
import { CanvasState, newId } from '../common'

export interface UseSelectionActionsParams {
  canvasRef: RefObject<HTMLCanvasElement | null>
  clipboard: RefObject<VectorElement[]>
  pageDataRef: RefObject<VectorPageData>
  pushHistory: () => void
  selectedIdsRef: RefObject<string[]>
  setCollapsedGroups: Dispatch<SetStateAction<Set<string>>>
  setCs: Dispatch<SetStateAction<CanvasState>>
  setNodeSel: Dispatch<SetStateAction<number[]>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setSelectedIds: Dispatch<SetStateAction<string[]>>
  t: TFunction<"paintsharp", undefined>
}

export function useSelectionActions(p: UseSelectionActionsParams) {
  const {
    canvasRef, clipboard, pageDataRef, pushHistory, selectedIdsRef, setCollapsedGroups, setCs, setNodeSel,
    setPageData, setSelectedIds, t,
  } = p


  const copySel  = useCallback(() => { clipboard.current = pageDataRef.current.elements.filter(e => selectedIdsRef.current.includes(e.id)).map(e => structuredClone(e)) }, [])
  const pasteSel = useCallback(() => {
    if (!clipboard.current.length) return
    pushHistory()
    const clones = clipboard.current.map(e => cloneEl(e, 16, 16))
    setPageData(prev => ({ ...prev, elements: [...prev.elements, ...clones.map((c, i) => ({ ...c, zIndex: prev.elements.length + i }))] }))
    setSelectedIds(clones.map(c => c.id))
  }, [pushHistory])
  const deleteSel = useCallback(() => {
    const sel = selectedIdsRef.current; if (!sel.length) return
    pushHistory()
    setPageData(prev => {
      // Deleting a group removes its whole subtree; then prune any emptied groups.
      const kill = new Set(sel)
      for (const id of sel) { const el = prev.elements.find(e => e.id === id); if (el && isContainer(el)) descendantIds(prev.elements, id).forEach(d => kill.add(d)) }
      // Removing a source also removes its derived clones.
      for (const e of prev.elements) if (e.symOf && kill.has(e.symOf)) kill.add(e.id)
      return { ...prev, elements: pruneEmptyGroups(prev.elements.filter(e => !kill.has(e.id))) }
    })
    setSelectedIds([])
  }, [pushHistory])
  const selectAll = useCallback(() => {
    const els = pageDataRef.current.elements
    setSelectedIds(els.filter(e => e.type !== 'group' && !effHidden(els, e) && !effLocked(els, e)).map(e => e.id))
  }, [])
  const cutSel = useCallback(() => { copySel(); deleteSel() }, [copySel, deleteSel])
  // Cross-module copy: selection → JSON envelope on the system clipboard,
  // pasteable as a rendered card in chat, office documents… (`core.data-card`).
  const copyForKubuno = useCallback(() => {
    const els = pageDataRef.current.elements
    const sel = new Set(selectedIdsRef.current)
    if (!sel.size) return
    // Containers travel with their whole subtree so the producer render is complete.
    for (const id of [...sel]) {
      const el = els.find(e => e.id === id)
      if (el && isContainer(el)) descendantIds(els, id).forEach(d => sel.add(d))
    }
    const picked = els.filter(e => sel.has(e.id)).map(e => structuredClone(e))
    const bbox = selBBox(picked.filter(e => e.type !== 'group')) ?? selBBox(picked)
    if (!bbox) return
    copyKubunoData(vectorsEnvelope(picked, bbox)).catch(() => {})
  }, [])
  // Paste without the cascade offset - clones land exactly on the originals.
  const pasteInPlace = useCallback(() => {
    if (!clipboard.current.length) return
    pushHistory()
    const clones = clipboard.current.map(e => cloneEl(e))
    setPageData(prev => ({ ...prev, elements: [...prev.elements, ...clones.map((c, i) => ({ ...c, zIndex: prev.elements.length + i }))] }))
    setSelectedIds(clones.map(c => c.id))
  }, [pushHistory])

  // ── Lock / hide (Illustrator Ctrl+2 / Ctrl+3 family) ─────────────────────────
  const lockSel = useCallback(() => {
    const sel = new Set(selectedIdsRef.current); if (!sel.size) return
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => sel.has(el.id) ? { ...el, locked: true } as VectorElement : el) }))
    setSelectedIds([])
  }, [pushHistory])
  const unlockAll = useCallback(() => {
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => el.locked ? { ...el, locked: false } as VectorElement : el) }))
  }, [pushHistory])
  const hideSel = useCallback(() => {
    const sel = new Set(selectedIdsRef.current); if (!sel.size) return
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => sel.has(el.id) ? { ...el, visible: false } as VectorElement : el) }))
    setSelectedIds([])
  }, [pushHistory])
  const showAll = useCallback(() => {
    pushHistory()
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => el.visible ? el : { ...el, visible: true } as VectorElement) }))
  }, [pushHistory])

  // Rotate the selection ±90° about its common centre (positions orbit, each
  // element's own rotation shifts by the same amount).
  const rotate90 = useCallback((dir: 1 | -1) => {
    const sel = selectedIdsRef.current
    const els = pageDataRef.current.elements.filter(e => sel.includes(e.id) && e.type !== 'group')
    if (!els.length) return
    const bb = selBBox(els)!
    const cx = bb.x + bb.w / 2, cy = bb.y + bb.h / 2
    pushHistory()
    const ids = new Set(els.map(e => e.id))
    setPageData(prev => ({ ...prev, elements: prev.elements.map(el => {
      if (!ids.has(el.id)) return el
      const b = elBBox(el)
      const ecx = b.x + b.w / 2, ecy = b.y + b.h / 2
      const dx = ecx - cx, dy = ecy - cy
      const nx = dir === 1 ? cx - dy : cx + dy
      const ny = dir === 1 ? cy + dx : cy - dx
      const moved = translateEl(el, nx - ecx, ny - ecy)
      return { ...moved, rotation: ((moved.rotation + dir * 90) % 360 + 360) % 360 } as VectorElement
    }) }))
  }, [pushHistory])

  // ── Zoom presets ─────────────────────────────────────────────────────────────
  const zoom100 = useCallback(() => {
    const canvas = canvasRef.current; if (!canvas) return
    const r = canvas.getBoundingClientRect()
    setCs(prev => {
      const k = 1 / prev.zoom
      return { ...prev, zoom: 1, panX: r.width / 2 - (r.width / 2 - prev.panX) * k, panY: r.height / 2 - (r.height / 2 - prev.panY) * k }
    })
  }, [])
  const zoomToSel = useCallback(() => {
    const els = pageDataRef.current.elements.filter(e => selectedIdsRef.current.includes(e.id) && e.type !== 'group')
    const bb = selBBox(els); if (!bb) return
    const canvas = canvasRef.current; if (!canvas) return
    const r = canvas.getBoundingClientRect()
    const pad = 60
    const zoom = Math.max(0.02, Math.min(20,
      (r.width - pad * 2) / Math.max(1, bb.w),
      (r.height - pad * 2) / Math.max(1, bb.h)))
    setCs({ zoom, panX: (r.width - bb.w * zoom) / 2 - bb.x * zoom, panY: (r.height - bb.h * zoom) / 2 - bb.y * zoom, rot: 0 })
  }, [])

  const clearGuides = useCallback(() => {
    if (!pageDataRef.current.guides?.length) return
    pushHistory()
    setPageData(prev => ({ ...prev, guides: [] }))
  }, [pushHistory])

  // Alt-click on a layer's eye: solo it (hide everything else) / restore all.
  const soloLayer = useCallback((id: string) => {
    setPageData(prev => {
      const els = prev.elements
      const target = els.find(e => e.id === id); if (!target) return prev
      const keep = new Set<string>([id])
      if (isContainer(target)) descendantIds(els, id).forEach(d => keep.add(d))
      let cur: VectorElement | undefined = target
      const seenAnc = new Set<string>()
      while (cur?.parentId && !seenAnc.has(cur.parentId)) {
        seenAnc.add(cur.parentId); keep.add(cur.parentId)
        cur = els.find(e => e.id === cur!.parentId)
      }
      const isSolo = els.every(e => keep.has(e.id) ? e.visible : !e.visible)
      return { ...prev, elements: els.map(e => ({ ...e, visible: isSolo ? true : keep.has(e.id) }) as VectorElement) }
    })
  }, [])

  // ── Grouping ─────────────────────────────────────────────────────────────────
  // Wrap the selected elements into a new `group` container (nestable).
  const groupSel = useCallback(() => {
    const sel = selectedIdsRef.current
    if (sel.length < 2) return
    pushHistory()
    const gid = `g-${newId()}`
    setPageData(prev => {
      const chosen = prev.elements.filter(e => sel.includes(e.id))
      if (chosen.length < 2) return prev
      const parents = new Set(chosen.map(c => c.parentId ?? null))
      const parentId = parents.size === 1 ? [...parents][0] : null
      const group: GroupElement = {
        id: gid, type: 'group', name: t('apex_group_name'),
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: Math.max(...chosen.map(c => c.zIndex)),
        fill: { type: 'none' }, stroke: null, parentId, collapsed: false,
      }
      return { ...prev, elements: [...prev.elements.map(el => sel.includes(el.id) ? { ...el, parentId: gid } as VectorElement : el), group] }
    })
  }, [pushHistory, t])
  // Dissolve the parent group(s) of the selection, reparenting children upward.
  const ungroupSel = useCallback(() => {
    const sel = selectedIdsRef.current
    if (!sel.length) return
    pushHistory()
    setPageData(prev => {
      const chosen = prev.elements.filter(e => sel.includes(e.id))
      // Groups to dissolve: selected groups themselves + immediate parents of selected leaves.
      const dissolve = new Set<string>()
      for (const c of chosen) {
        if (c.type === 'group') dissolve.add(c.id)
        else if (c.parentId) dissolve.add(c.parentId)
      }
      if (!dissolve.size) return prev
      const grandparent = new Map<string, string | null>()
      for (const id of dissolve) grandparent.set(id, prev.elements.find(g => g.id === id)?.parentId ?? null)
      const elements = prev.elements
        .filter(e => !dissolve.has(e.id))
        .map(e => e.parentId && dissolve.has(e.parentId) ? { ...e, parentId: grandparent.get(e.parentId) ?? null } as VectorElement : e)
      return { ...prev, elements }
    })
  }, [pushHistory])

  // ── Clipping mask (Illustrator Ctrl+7 family) ────────────────────────────────
  // Wrap the selection in a `clipped` group: the TOPMOST selected object becomes
  // the mask, everything below it is clipped to its shape.
  const makeClipMask = useCallback(() => {
    const sel = selectedIdsRef.current
    if (sel.length < 2) return
    pushHistory()
    const gid = `g-${newId()}`
    setPageData(prev => {
      const chosen = prev.elements.filter(e => sel.includes(e.id) && !e.symOf)
      if (chosen.length < 2) return prev
      const parents = new Set(chosen.map(c => c.parentId ?? null))
      const parentId = parents.size === 1 ? [...parents][0] : null
      const group: GroupElement = {
        id: gid, type: 'group', name: t('apex_clip_group_name'),
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: Math.max(...chosen.map(c => c.zIndex)),
        fill: { type: 'none' }, stroke: null, parentId, collapsed: false, clipped: true,
      }
      return { ...prev, elements: [...prev.elements.map(el => sel.includes(el.id) && !el.symOf ? { ...el, parentId: gid } as VectorElement : el), group] }
    })
    setSelectedIds([gid])
  }, [pushHistory, t])
  // Release: dissolve the clipped group(s), children (mask included) come back
  // as ordinary siblings - mirrors ungroupSel but only touches clipped groups.
  const releaseClipMask = useCallback(() => {
    const sel = selectedIdsRef.current
    if (!sel.length) return
    const els = pageDataRef.current.elements
    const dissolve = new Set<string>()
    for (const id of sel) {
      let cur = els.find(e => e.id === id)
      // A selected child releases its enclosing clip group too.
      while (cur) {
        if (cur.type === 'group' && (cur as GroupElement).clipped) { dissolve.add(cur.id); break }
        cur = cur.parentId ? els.find(e => e.id === cur!.parentId) : undefined
      }
    }
    if (!dissolve.size) return
    pushHistory()
    setPageData(prev => {
      const grandparent = new Map<string, string | null>()
      for (const id of dissolve) grandparent.set(id, prev.elements.find(g => g.id === id)?.parentId ?? null)
      const elements = prev.elements
        .filter(e => !dissolve.has(e.id))
        .map(e => e.parentId && dissolve.has(e.parentId) ? { ...e, parentId: grandparent.get(e.parentId) ?? null } as VectorElement : e)
      return { ...prev, elements }
    })
    setSelectedIds([])
  }, [pushHistory])

  // ── Layers panel actions ─────────────────────────────────────────────────────
  // Reparent / reorder via drag-and-drop in the layers tree.
  const reparent = useCallback((dragId: string, targetId: string, zone: 'before' | 'after' | 'inside') => {
    pushHistory()
    setPageData(prev => ({ ...prev, elements: moveElement(prev.elements, dragId, targetId, zone) }))
  }, [pushHistory])
  // Inline rename of any layer / group.
  const renameEl = useCallback((id: string, name: string) => {
    setPageData(prev => ({ ...prev, elements: prev.elements.map(e => e.id === id ? { ...e, name } as VectorElement : e) }))
  }, [])
  // New empty folder (group), or wrap the current selection when ≥ 2 are selected.
  const newFolder = useCallback(() => {
    const sel = selectedIdsRef.current
    if (sel.length >= 2) { groupSel(); return }
    pushHistory()
    setPageData(prev => {
      const sole = prev.elements.find(e => e.id === sel[0])
      const parentId = sole?.parentId ?? null
      const group: GroupElement = {
        id: `g-${newId()}`, type: 'group', name: t('apex_group_name'),
        x: 0, y: 0, w: 0, h: 0, rotation: 0, visible: true, locked: false,
        opacity: 100, zIndex: prev.elements.length, fill: { type: 'none' }, stroke: null,
        parentId, collapsed: false,
      }
      return { ...prev, elements: [...prev.elements, group] }
    })
  }, [pushHistory, t, groupSel])
  // Select from the layers panel. A leaf selects itself. A container toggles: first
  // click selects its CONTENTS (source leaves - you can edit them); clicking it again
  // (contents already selected) collapses to the container as a single UNIT object
  // whose selection box covers everything (move/rotate the whole thing).
  const selectFromPanel = useCallback((id: string, additive: boolean) => {
    const els = pageDataRef.current.elements
    const el = els.find(e => e.id === id)
    setSelectedIds(prev => {
      let ids: string[]
      if (el && isContainer(el)) {
        const contents = descendantLeaves(els, id).filter(e => !e.symOf).map(e => e.id)
        const isContents = contents.length > 0 && prev.length === contents.length && contents.every(c => prev.includes(c))
        ids = isContents ? [id] : (contents.length ? contents : [id])
      } else {
        ids = [id]
      }
      return additive ? Array.from(new Set([...prev, ...ids])) : ids
    })
    setNodeSel([])
  }, [])
  const toggleCollapse = useCallback((id: string) => {
    setCollapsedGroups(prev => { const n = new Set(prev); n.has(id) ? n.delete(id) : n.add(id); return n })
  }, [])
  return {
    copySel, pasteSel, deleteSel, selectAll, cutSel, copyForKubuno, pasteInPlace, lockSel, unlockAll, hideSel,
    showAll, rotate90, zoom100, zoomToSel, clearGuides, soloLayer, groupSel, ungroupSel, makeClipMask,
    releaseClipMask, reparent, renameEl, newFolder, selectFromPanel, toggleCollapse,
  }
}
