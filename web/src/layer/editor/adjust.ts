import { filterDefaults, type FilterFn, type FilterDef } from '../layerFilters'
import { findInTree } from '../model/tree'
import { ADJUST_ZERO, applyAdjustments } from '../imaging/adjustments'
import { FILTER_ZERO, applyFilters } from '../imaging/filters'
import type { EditorState, EditorApi } from './context'

export function makeAdjust(S: EditorState, F: EditorApi) {
  const { activeRef, adjBaseRef, adjGray, adjInvert, adjust, adjustDirty, docSize, filtBaseRef, filter, filterDialogBase, filterDialogRef, filterDirty, filterPreviewRaf, layersRef, selMask, setAdjGray, setAdjInvert, setAdjust, setFilter, setFilterDialog } = S

  // Capture / refresh the base snapshot for the active layer.
  function ensureAdjBase(): Uint8Array | null {
    const id = activeRef.current
    if (!id) return null
    if (adjBaseRef.current && adjBaseRef.current.id === id) return adjBaseRef.current.px
    const px = F.readTex(id)
    if (!px) return null
    adjBaseRef.current = { id, px }
    return px
  }


  // Reset adjustment UI + restore original pixels if a preview is live.
  function resetAdjust() {
    const base = adjBaseRef.current
    if (base) {
      // Restore original pixels (copy to avoid mutation of the snapshot)
      const px = new Uint8Array(base.px.length)
      px.set(base.px)
      F.writeTex(base.id, px)
    }
    adjBaseRef.current = null
    setAdjust(ADJUST_ZERO)
    setAdjInvert(false)
    setAdjGray(false)
  }


  // Commit the current preview as a real edit (undoable).
  function applyAdjust() {
    const id = activeRef.current
    if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked) return
    const base = adjBaseRef.current
    if (!base || base.id !== id) { resetAdjust(); return }
    if (!adjustDirty) { resetAdjust(); return }
    // pushUndo records the *current* (preview) pixels - restore base first so undo
    // captures the original, then write the final result.
    const result = applyAdjustments(base.px, adjust, adjInvert, adjGray)
    const orig = new Uint8Array(base.px.length); orig.set(base.px)
    F.writeTex(id, orig)          // texture back to original
    F.pushUndo()                  // snapshot original for undo
    F.writeTex(id, result)        // commit final
    adjBaseRef.current = null
    setAdjust(ADJUST_ZERO)
    setAdjInvert(false)
    setAdjGray(false)
  }

  function ensureFiltBase(): Uint8Array | null {
    const id = activeRef.current
    if (!id) return null
    if (filtBaseRef.current && filtBaseRef.current.id === id) return filtBaseRef.current.px
    const px = F.readTex(id); if (!px) return null
    filtBaseRef.current = { id, px }
    return px
  }

  function resetFilter() {
    const base = filtBaseRef.current
    if (base) { const px = new Uint8Array(base.px.length); px.set(base.px); F.writeTex(base.id, px) }
    filtBaseRef.current = null
    setFilter(FILTER_ZERO)
  }

  function applyFilter() {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked) return
    const base = filtBaseRef.current
    if (!base || base.id !== id || !filterDirty) { resetFilter(); return }
    const { w, h } = docSize.current
    const result = applyFilters(base.px, w, h, filter)
    const orig = new Uint8Array(base.px.length); orig.set(base.px)
    F.writeTex(id, orig); F.pushUndo(); F.writeTex(id, result)
    filtBaseRef.current = null
    setFilter(FILTER_ZERO)
  }


  // Run a filter against a base buffer, honouring the active selection (graded
  // blend) exactly like Photoshop applies a filter within a selection.
  function runFilterOnBase(fn: FilterFn, base: Uint8Array): Uint8Array | null {
    const { w, h } = docSize.current
    let result: Uint8Array
    try { result = fn(base, w, h) } catch (e) { console.error('filter failed', e); return null }
    const sel = selMask.current
    if (sel) {
      const out = new Uint8Array(base.length)
      for (let p = 0; p < w * h; p++) {
        const cov = sel[p] / 255, i = p * 4
        if (cov <= 0) { out[i] = base[i]; out[i+1] = base[i+1]; out[i+2] = base[i+2]; out[i+3] = base[i+3]; continue }
        if (cov >= 1) { out[i] = result[i]; out[i+1] = result[i+1]; out[i+2] = result[i+2]; out[i+3] = result[i+3]; continue }
        for (let c = 0; c < 4; c++) out[i+c] = Math.round(base[i+c] * (1 - cov) + result[i+c] * cov)
      }
      result = out
    }
    return result
  }


  // One-click filter (no parameters): snapshot for undo, apply, upload.
  function applyLayerFilter(fn: FilterFn) {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked || layer.children) return
    const src = F.readTex(id); if (!src) return
    const result = runFilterOnBase(fn, src); if (!result) return
    F.pushUndo(id)
    F.writeTex(id, result)
  }


  function openFilter(def: FilterDef) {
    const id = activeRef.current; if (!id) return
    const layer = findInTree(layersRef.current, id)
    if (!layer || layer.locked || layer.children) return
    if (def.params.length === 0) { applyLayerFilter(def.make(filterDefaults(def))); return }
    const src = F.readTex(id); if (!src) return
    const snap = new Uint8Array(src.length); snap.set(src)
    filterDialogBase.current = { id, px: snap }
    setFilterDialog({ def, values: filterDefaults(def), preview: true })
  }


  // Debounced on-canvas preview: apply the filter to the pristine base and upload
  // it to the layer texture without touching undo history.
  function previewFilter(values: Record<string, number>, on: boolean) {
    const base = filterDialogBase.current
    const dlg = filterDialogRef.current
    if (!base || !dlg) return
    if (filterPreviewRaf.current != null) { cancelAnimationFrame(filterPreviewRaf.current); filterPreviewRaf.current = null }
    if (!on) { F.writeTex(base.id, base.px); return }   // preview off → show original
    filterPreviewRaf.current = requestAnimationFrame(() => {
      filterPreviewRaf.current = null
      const result = runFilterOnBase(dlg.def.make(values), base.px)
      if (result) F.writeTex(base.id, result)
    })
  }


  function commitFilter() {
    const base = filterDialogBase.current
    const dlg = filterDialogRef.current
    if (!base || !dlg) { closeFilterDialog(false); return }
    const result = runFilterOnBase(dlg.def.make(dlg.values), base.px)
    F.writeTex(base.id, base.px)   // restore, so pushUndo snapshots the true original
    F.pushUndo(base.id)
    if (result) F.writeTex(base.id, result)
    closeFilterDialog(true)
  }


  function closeFilterDialog(committed: boolean) {
    const base = filterDialogBase.current
    if (!committed && base) F.writeTex(base.id, base.px)   // cancel → restore original
    if (filterPreviewRaf.current != null) { cancelAnimationFrame(filterPreviewRaf.current); filterPreviewRaf.current = null }
    filterDialogBase.current = null
    setFilterDialog(null)
  }

  return { ensureAdjBase, resetAdjust, applyAdjust, ensureFiltBase, resetFilter, applyFilter, runFilterOnBase, applyLayerFilter, openFilter, previewFilter, commitFilter, closeFilterDialog }
}
