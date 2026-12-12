import type { LayerStructureItem } from '../../api'

/** Kind filter of the layers panel (Photoshop's "Type" row). */
export type LayerKindFilter = 'raster' | 'adjustment' | 'text' | 'group'

export type Tool = 'select' | 'brush' | 'eraser' | 'eyedrop' | 'fill' | 'hand' | 'crop' | 'text' | 'rect-sel' | 'ellipse-sel' | 'lasso' | 'magic' | 'transform' | 'zoom' | 'rotate'

// Undo/Redo entries. Entries snapshot only the touched sub-rectangle of a layer
// (a brush stroke stores its bounding box, not the whole document), bounded by
// a total byte budget instead of a tiny fixed depth.
// A pixel entry is a dirty rect inside one layer, expressed in the geometry
// that was current when it was recorded. A doc entry is a whole-document
// snapshot, needed because crop / rotate / resize change that very geometry -
// without it those operations could not be undone at all, and the stack had to
// be thrown away (which is exactly what used to happen).
export type PxEntry  = { kind: 'px'; id: string; x: number; y: number; w: number; h: number; px: Uint8Array }
export type DocEntry = {
  kind: 'doc'; w: number; h: number
  texes: { id: string; px: Uint8Array }[]
  layers: LayerStructureItem[]
  activeId: string | null
}
export type UndoEntry = PxEntry | DocEntry

export type DocOp =
  | { kind: 'crop'; rect: { x: number; y: number; w: number; h: number } }
  | { kind: 'rot90cw' | 'rot90ccw' | 'rot180' | 'flipH' | 'flipV' }


// Embedded mode: the SAME raster editor mounted inside another app (Keyframe draws
// a cel). Server doc loading/saving is bypassed - seeded from a PNG in memory and
// every edit reported through onCommit - so all of Layer's tools stay available.
export interface LayerEmbed {
  width:    number
  height:   number
  initial:  string | null   // PNG data URL of the current cel, or null
  onCommit: (png: string) => void
  onClose:  () => void
  title?:   string
}
