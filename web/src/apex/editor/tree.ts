import { type VectorElement, type GroupElement, type SymmetryElement, type VectorPageData } from '../../api'
import { isContainer, selBBox } from './geometry'
import { elPath2D } from './render'
import { elementToRings } from './curveFit'

// ── Hierarchical layers (parentId + `group` container elements) ─────────────────
export const ROOT = '__root__'
export function pkey(el: { parentId?: string | null }): string { return el.parentId ?? ROOT }
// Direct children of a parent (ROOT for top level), in sibling z-order.
export function childrenOf(els: VectorElement[], parentId: string): VectorElement[] {
  return els.filter(e => pkey(e) === parentId).sort((a, b) => a.zIndex - b.zIndex)
}
// All descendant ids of a container (containers + leaves), excluding it.
export function descendantIds(els: VectorElement[], groupId: string): Set<string> {
  const out = new Set<string>()
  const walk = (pid: string) => {
    for (const e of els) if (pkey(e) === pid && !out.has(e.id)) { out.add(e.id); if (isContainer(e)) walk(e.id) }
  }
  walk(groupId)
  return out
}
// Non-container descendant leaves of a container.
export function descendantLeaves(els: VectorElement[], groupId: string): VectorElement[] {
  return [...descendantIds(els, groupId)].map(id => els.find(e => e.id === id)!).filter(e => e && !isContainer(e))
}
// Expand a selection for a unit MOVE/ROTATE: any selected container also drags its
// whole subtree - source leaves AND sub-containers (nested groups/symmetries carry
// x/y or cx/cy + rotation that must transform too). Clones are regenerated, excluded.
export function expandUnitForMove(els: VectorElement[], ids: string[]): string[] {
  const out = new Set(ids)
  for (const id of ids) {
    const el = els.find(e => e.id === id)
    if (el && isContainer(el)) for (const d of descendantIds(els, id)) {
      const de = els.find(e => e.id === d)
      if (de && !de.symOf) out.add(d)
    }
  }
  return [...out]
}
// Nearest ancestor SYMMETRY container of an element (itself if it is one), or null.
// The pattern (sources + clones) is one object; this is the id to select/transform.
export function symContainerOf(els: VectorElement[], id: string): string | null {
  let cur = els.find(e => e.id === id)
  const seen = new Set<string>()
  while (cur && !seen.has(cur.id)) {
    if (cur.type === 'symmetry') return cur.id
    seen.add(cur.id)
    cur = cur.parentId ? els.find(e => e.id === cur!.parentId) : undefined
  }
  return null
}
// True if `el` or any ancestor group is hidden / locked (cascades).
export function ancestorFlag(els: VectorElement[], el: VectorElement, flag: 'visible' | 'locked'): boolean {
  let cur: VectorElement | undefined = el
  const seen = new Set<string>()
  while (cur) {
    if (flag === 'visible' ? !cur.visible : cur.locked) return true
    if (!cur.parentId || seen.has(cur.parentId)) break
    seen.add(cur.parentId)
    cur = els.find(e => e.id === cur!.parentId)
  }
  return false
}
export function effHidden(els: VectorElement[], el: VectorElement) { return ancestorFlag(els, el, 'visible') }
export function effLocked(els: VectorElement[], el: VectorElement) { return ancestorFlag(els, el, 'locked') }

// Leaf elements (with cascaded alpha) in depth-first render order.
// Single pass to bucket children by parent (was O(n²) with per-node filters).
// Paint-order entry: a leaf to paint, or a clip scope delimiter. `clipEnter`
// carries the mask's leaf shapes (world coords); the renderer clips until the
// matching `clipExit`. Scopes nest with save/restore.
export type RenderEntry =
  | { el: VectorElement; alpha: number }
  | { clipEnter: VectorElement[] }
  | { clipExit: true }

export function renderOrder(els: VectorElement[]): RenderEntry[] {
  const byParent = new Map<string, VectorElement[]>()
  for (const e of els) {
    const k = pkey(e)
    const arr = byParent.get(k)
    if (arr) arr.push(e); else byParent.set(k, [e])
  }
  for (const arr of byParent.values()) arr.sort((a, b) => a.zIndex - b.zIndex)
  const out: RenderEntry[] = []
  // Leaf shapes of a mask child (itself possibly a container).
  const maskLeaves = (el: VectorElement): VectorElement[] => {
    if (!isContainer(el)) return el.visible ? [el] : []
    return (byParent.get(el.id) ?? []).flatMap(maskLeaves)
  }
  const walk = (parentId: string, vis: boolean, alpha: number) => {
    for (const el of byParent.get(parentId) ?? []) {
      const v = vis && el.visible
      const a = alpha * (el.opacity / 100)
      if (el.type === 'group' && (el as GroupElement).clipped) {
        const kids = byParent.get(el.id) ?? []
        if (!v || kids.length < 2) continue        // mask alone (or hidden): nothing to paint
        const mask = kids[kids.length - 1]         // topmost child = the mask
        const shapes = maskLeaves(mask)
        if (!shapes.length) continue
        out.push({ clipEnter: shapes })
        for (const kid of kids.slice(0, -1)) {
          const kv = v && kid.visible
          const ka = a * (kid.opacity / 100)
          if (isContainer(kid)) walk(kid.id, kv, ka)
          else if (kv) out.push({ el: kid, alpha: ka })
        }
        out.push({ clipExit: true })
      } else if (isContainer(el)) walk(el.id, v, a)
      else if (v) out.push({ el, alpha: a })
    }
  }
  walk(ROOT, true, 1)
  return out
}
// Only the paintable leaves, in paint order - for hit-testing and export flows
// that don't care about clip scopes.
export function renderLeaves(els: VectorElement[]): { el: VectorElement; alpha: number }[] {
  return renderOrder(els).filter((e): e is { el: VectorElement; alpha: number } => 'el' in e)
}
// World-space Path2D of a mask shape (its rotation baked in).
export function worldClipPath(shapes: VectorElement[]): Path2D {
  const clip = new Path2D()
  for (const m of shapes) {
    const p = elPath2D(m)
    if (!p) continue
    let mtx: DOMMatrix | undefined
    if (m.rotation) {
      const cx = m.x + m.w / 2, cy = m.y + m.h / 2
      mtx = new DOMMatrix().translateSelf(cx, cy).rotateSelf(m.rotation).translateSelf(-cx, -cy)
    }
    clip.addPath(p, mtx)
  }
  return clip
}
// Union bbox of a group's descendant leaves.
export function groupBBox(els: VectorElement[], groupId: string): { x: number; y: number; w: number; h: number } | null {
  return selBBox(descendantLeaves(els, groupId))
}
// Oriented bounding box of a container's pattern, tight in the frame's rotated space
// (pivot = symmetry centre). Lets the selection box TILT with the symmetry rotation.
// Returns local AABB (lx,ly,lw,lh) + pivot (px,py) + angle°; draw by rotating the
// canvas by `ang` about (px,py) then using the local rect.
export function orientedContainerBox(els: VectorElement[], container: VectorElement):
  { px: number; py: number; ang: number; lx: number; ly: number; lw: number; lh: number } | null {
  const ang = container.rotation || 0   // groups AND symmetries carry a frame angle now
  const gb = groupBBox(els, container.id)
  // Symmetry pivots on its centre; a group pivots on its content AABB centre.
  const px = container.type === 'symmetry' ? (container as SymmetryElement).cx : (gb ? gb.x + gb.w / 2 : 0)
  const py = container.type === 'symmetry' ? (container as SymmetryElement).cy : (gb ? gb.y + gb.h / 2 : 0)
  if (!ang) { if (!gb) return null; return { px, py, ang: 0, lx: gb.x, ly: gb.y, lw: gb.w, lh: gb.h } }
  const a = (-ang * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
  for (const leaf of descendantLeaves(els, container.id)) {
    for (const ring of elementToRings(leaf, 6)) {
      for (const [x, y] of ring) {
        const dx = x - px, dy = y - py
        const lx = px + c * dx - s * dy, ly = py + s * dx + c * dy   // un-rotate around pivot
        if (lx < minX) minX = lx; if (lx > maxX) maxX = lx
        if (ly < minY) minY = ly; if (ly > maxY) maxY = ly
      }
    }
  }
  if (!isFinite(minX)) { if (!gb) return null; return { px, py, ang: 0, lx: gb.x, ly: gb.y, lw: gb.w, lh: gb.h } }
  return { px, py, ang, lx: minX, ly: minY, lw: maxX - minX, lh: maxY - minY }
}
// Remove container elements with no children left (after delete/ungroup). A
// symmetry container is empty when it has no SOURCE (non-clone) child.
export function pruneEmptyGroups(els: VectorElement[]): VectorElement[] {
  let cur = els
  for (;;) {
    const empty = new Set(cur.filter(e => isContainer(e) &&
      !cur.some(c => c.parentId === e.id && !c.symOf)).map(e => e.id))
    if (!empty.size) return cur
    cur = cur.filter(e => !empty.has(e.id))
  }
}
// Move `dragId` relative to `targetId` in the layer tree. `zone`:
//   'inside' → become last child of target (must be a group)
//   'before'/'after' → sibling of target, visually above/below it
// Returns the new element list with sibling z-order renumbered. No-op on cycles.
export function moveElement(els: VectorElement[], dragId: string, targetId: string, zone: 'before' | 'after' | 'inside'): VectorElement[] {
  const drag = els.find(e => e.id === dragId), target = els.find(e => e.id === targetId)
  if (!drag || !target || dragId === targetId) return els
  // Symmetry clones are managed by the reconciler - never move them by hand.
  if (drag.symOf) return els
  const newParent: string | null = zone === 'inside' && isContainer(target) ? target.id : (target.parentId ?? null)
  // Guard against dropping a container into itself or a descendant.
  if (isContainer(drag)) {
    if (newParent === drag.id) return els
    const desc = descendantIds(els, drag.id)
    if (newParent && desc.has(newParent)) return els
  }
  // Visual order = front (highest z) first.
  const sibs = els.filter(e => (e.parentId ?? null) === newParent && e.id !== dragId).sort((a, b) => b.zIndex - a.zIndex)
  let insertIdx: number
  if (zone === 'inside') insertIdx = 0
  else { const ti = sibs.findIndex(s => s.id === targetId); insertIdx = ti < 0 ? sibs.length : (zone === 'after' ? ti + 1 : ti) }
  const moved = { ...drag, parentId: newParent } as VectorElement
  sibs.splice(insertIdx, 0, moved)
  const n = sibs.length
  const zmap = new Map(sibs.map((s, i) => [s.id, n - 1 - i]))   // first (front) → highest z
  return els.map(e => zmap.has(e.id) ? { ...(e.id === dragId ? moved : e), zIndex: zmap.get(e.id)! } as VectorElement : e)
}

// One-time migration: legacy flat `groupId` → a `group` element per distinct id.
export function migrateGroups(pd: VectorPageData): VectorPageData {
  const legacy = pd.elements.filter(e => (e as { groupId?: string }).groupId != null)
  if (!legacy.length) return pd
  const groups = new Map<string, GroupElement>()
  let z = pd.elements.length
  const elements = pd.elements.map(e => {
    const gid = (e as { groupId?: string }).groupId
    const { groupId: _g, ...rest } = e as VectorElement & { groupId?: string }
    if (gid == null) return rest as VectorElement
    if (!groups.has(gid)) {
      groups.set(gid, {
        id: gid, type: 'group', name: 'Groupe', x: 0, y: 0, w: 0, h: 0,
        rotation: 0, visible: true, locked: false, opacity: 100, zIndex: z++,
        fill: { type: 'none' }, stroke: null, parentId: null,
      })
    }
    return { ...rest, parentId: gid } as VectorElement
  })
  return { ...pd, elements: [...elements, ...groups.values()] }
}