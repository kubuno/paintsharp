// Vertex editor: geometry/scene helpers and sculpt-brush catalog.
import * as THREE from 'three'
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { Layers, Minus, Pen, Minimize2, Scissors, Grab, Spline, Waves, Slice, PaintBucket, Tornado, MoveHorizontal, SquareStack, Expand } from 'lucide-react'
import { DEFAULT_SETTINGS, type BrushBase, type BrushDef, type FalloffKind } from '../vertexSculpt'
import { C, PrimType } from './model'
import { LucideIcon } from './Panels'

// TRS → Matrix4 (container propagation math).
export function composeMatrix(p: [number, number, number], r?: [number, number, number], s?: [number, number, number]): THREE.Matrix4 {
  const rot = r ?? [0, 0, 0], sc = s ?? [1, 1, 1]
  return new THREE.Matrix4().compose(
    new THREE.Vector3(p[0], p[1], p[2]),
    new THREE.Quaternion().setFromEuler(new THREE.Euler(rot[0], rot[1], rot[2])),
    new THREE.Vector3(sc[0], sc[1], sc[2]),
  )
}
// Outliner display order: each container immediately followed by its children.
export function outlinerOrder(objects: SceneObject[]): SceneObject[] {
  const out: SceneObject[] = []
  const seen = new Set<string>()
  for (const o of objects) {
    if (o.parentId) continue                       // placed under its container
    out.push(o); seen.add(o.id)
    if (o.primType === 'container') for (const c of objects) if (c.parentId === o.id) { out.push(c); seen.add(c.id) }
  }
  for (const o of objects) if (!seen.has(o.id)) out.push(o)   // orphans (dangling parentId)
  return out
}
// All objects nested (transitively) under a container.
export function collectDescendants(rootId: string, all: SceneObject[]): Set<string> {
  const kids = new Set<string>()
  let frontier = [rootId]
  while (frontier.length) {
    const next: string[] = []
    for (const o of all) {
      if (o.parentId && frontier.includes(o.parentId) && !kids.has(o.id)) { kids.add(o.id); next.push(o.id) }
    }
    frontier = next
  }
  return kids
}

// Persisted per-mesh data. For primitives only deformed positions / paint buffers
// are stored (topology is regenerated from `primType`); custom meshes also carry
// their full topology (index + uvs).
export interface MeshData {
  positions: number[]            // flat xyz, deformed vertices
  index?:    number[]            // custom topology only
  uvs?:      number[]            // custom topology only
  colors?:   number[]            // vertex-paint colors (flat rgb)
  weights?:  number[]            // weight-paint values 0..1
  texture?:  string             // texture-paint canvas as a data URL
}

export interface SceneObject {
  id:       string
  name:     string
  primType: PrimType
  visible:  boolean
  position: [number, number, number]
  color?:     string
  roughness?: number
  metalness?: number
  rotation?:  [number, number, number]
  scale?:     [number, number, number]
  shadeFlat?: boolean            // flat (faceted) vs smooth shading
  opacity?:   number             // 1 = opaque (default)
  locked?:    boolean            // outliner lock: not selectable in the viewport
  mesh?:      MeshData            // deformed geometry / paint state (persisted)
  parentId?:  string             // container this object belongs to (proportional group)
}

// ── Geometry ──────────────────────────────────────────────────────────────────
// High-resolution base primitives so sculpting has vertices to move.
export function createBaseGeometry(primType: PrimType): THREE.BufferGeometry {
  switch (primType) {
    case 'sphere':    return new THREE.SphereGeometry(0.8, 48, 48)
    case 'cylinder':  return new THREE.CylinderGeometry(0.5, 0.5, 1.5, 32, 12)
    case 'torus':     return new THREE.TorusGeometry(0.7, 0.25, 32, 64)
    case 'cone':      return new THREE.ConeGeometry(0.6, 1.4, 36, 16)
    case 'plane':     return new THREE.PlaneGeometry(1.6, 1.6, 28, 28)
    case 'capsule':   return new THREE.CapsuleGeometry(0.45, 0.8, 12, 32)
    case 'torusknot': return new THREE.TorusKnotGeometry(0.5, 0.16, 128, 24)
    case 'icosphere': {
      // Icosahedron faces don't share vertices → merge so sculpting stays watertight.
      const g = mergeVertices(new THREE.IcosahedronGeometry(0.85, 4))
      g.computeVertexNormals()
      return g
    }
    default:          return new THREE.BoxGeometry(1, 1, 1, 12, 12, 12)
  }
}

// Builds the live geometry for an object, including imported (custom) topology.
export function buildGeometry(obj: SceneObject): THREE.BufferGeometry {
  if (obj.primType === 'container') return new THREE.BoxGeometry(1, 1, 1)   // no real mesh
  if (obj.primType === 'custom' && obj.mesh) {
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(obj.mesh.positions, 3))
    if (obj.mesh.index) g.setIndex(obj.mesh.index)
    if (obj.mesh.uvs)   g.setAttribute('uv', new THREE.Float32BufferAttribute(obj.mesh.uvs, 2))
    g.computeVertexNormals()
    return g
  }
  return createBaseGeometry(obj.primType)
}

// Cached vertex/triangle counts per primitive (their topology never changes),
// so live HUD/status stats never rebuild geometries.
export const PRIM_STATS: Partial<Record<PrimType, { v: number; f: number }>> = {}
export function objStats(o: SceneObject): { v: number; f: number } {
  if (o.primType === 'container') return { v: 0, f: 0 }
  if (o.primType !== 'custom' && !PRIM_STATS[o.primType]) {
    const g = createBaseGeometry(o.primType)
    const idx = g.getIndex()
    PRIM_STATS[o.primType] = {
      v: g.attributes.position.count,
      f: Math.round((idx ? idx.count : g.attributes.position.count) / 3),
    }
    g.dispose()
  }
  const base = PRIM_STATS[o.primType]
  const v = o.mesh?.positions ? Math.round(o.mesh.positions.length / 3) : (base?.v ?? 0)
  const f = o.mesh?.index ? Math.round(o.mesh.index.length / 3)
    : base ? base.f
    : o.mesh?.positions ? Math.round(o.mesh.positions.length / 9) : 0
  return { v, f }
}

// Round a numeric buffer to keep serialized scenes compact.
export function roundArr(arr: ArrayLike<number>, prec = 1e4): number[] {
  const out = new Array<number>(arr.length)
  for (let i = 0; i < arr.length; i++) out[i] = Math.round(arr[i] * prec) / prec
  return out
}

// Snapshot a mesh's deformed geometry + paint buffers into a serializable payload.
export function serializeMesh(
  geo: THREE.BufferGeometry, primType: PrimType,
  vColors: Float32Array | null, weights: Float32Array | null,
  texCanvas: HTMLCanvasElement | null, prev?: MeshData,
): MeshData {
  const pos = geo.attributes.position as THREE.BufferAttribute
  const out: MeshData = { positions: roundArr(pos.array as ArrayLike<number>) }
  if (primType === 'custom') {
    const idx = geo.getIndex()
    if (idx) out.index = Array.from(idx.array as ArrayLike<number>)
    const uv = geo.getAttribute('uv') as THREE.BufferAttribute | undefined
    if (uv) out.uvs = roundArr(uv.array as ArrayLike<number>)
  }
  if (vColors && vColors.some(v => v !== 1)) out.colors = roundArr(vColors, 1e3)
  if (weights && weights.some(w => w > 0)) out.weights = roundArr(weights, 1e3)
  const tex = texCanvas ? texCanvas.toDataURL('image/png') : prev?.texture
  if (tex) out.texture = tex
  return out
}

// ── Mesh modifiers (Blender-style) ──────────────────────────────────────────────
// Snapshot a welded geometry into custom-topology MeshData (positions + index + uvs).
export function geometryToMeshData(geo: THREE.BufferGeometry): MeshData {
  const pos = geo.attributes.position as THREE.BufferAttribute
  const out: MeshData = { positions: roundArr(pos.array as ArrayLike<number>) }
  const idx = geo.getIndex()
  if (idx) out.index = Array.from(idx.array as ArrayLike<number>)
  const uv = geo.getAttribute('uv') as THREE.BufferAttribute | undefined
  if (uv) out.uvs = roundArr(uv.array as ArrayLike<number>)
  return out
}

// Mean triangle edge length of a non-indexed geometry (drives subdivision density).
export function meanEdgeLength(geo: THREE.BufferGeometry): number {
  const pos = geo.attributes.position as THREE.BufferAttribute
  const a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3()
  let sum = 0, n = 0
  for (let i = 0; i + 2 < pos.count; i += 3) {
    a.fromBufferAttribute(pos, i); b.fromBufferAttribute(pos, i + 1); c.fromBufferAttribute(pos, i + 2)
    sum += a.distanceTo(b) + b.distanceTo(c) + c.distanceTo(a); n += 3
  }
  return n ? sum / n : 0.1
}

// Subdivide: split faces (one level) then weld coincident vertices so the result
// stays watertight for sculpting. Returns a fresh welded geometry.
export async function subdivideGeometry(src: THREE.BufferGeometry): Promise<THREE.BufferGeometry> {
  const { TessellateModifier } = await import('three/examples/jsm/modifiers/TessellateModifier.js')
  const ni = src.index ? src.toNonIndexed() : src.clone()
  const target = meanEdgeLength(ni) * 0.6      // < mean edge → every face splits at least once
  const tess = new (TessellateModifier as any)(target, 1)
  const out: THREE.BufferGeometry = tess.modify(ni)
  out.deleteAttribute('normal')                // interpolated normals would block welding
  const welded = mergeVertices(out)
  welded.computeVertexNormals()
  ni.dispose(); out.dispose()
  return welded
}

// Decimate: weld, drop a fraction of vertices via quadric simplification, re-weld.
export async function decimateGeometry(src: THREE.BufferGeometry, ratio: number): Promise<THREE.BufferGeometry> {
  const { SimplifyModifier } = await import('three/examples/jsm/modifiers/SimplifyModifier.js')
  const ni = src.index ? src.toNonIndexed() : src.clone()
  ni.deleteAttribute('normal')
  const welded = mergeVertices(ni)
  const remove = Math.max(1, Math.floor(welded.attributes.position.count * ratio))
  const simplified: THREE.BufferGeometry = new (SimplifyModifier as any)().modify(welded, remove)
  const reweld = mergeVertices(simplified.index ? simplified.toNonIndexed() : simplified)
  reweld.computeVertexNormals()
  ni.dispose(); welded.dispose(); simplified.dispose()
  return reweld
}

// ── Sculpt brush library (metadata + persistence) ─────────────────────────────
// The deformation algorithms live in vertexSculpt.ts; here we describe the
// built-in brushes (icon, colour, group) and persist user customisation.
export type BrushGroup = 'add' | 'surface' | 'deform'
export const BRUSH_META: Record<BrushBase, {
  labelKey: string; label: string; Icon: LucideIcon; color: string; group: BrushGroup
}> = {
  draw:      { labelKey: 'vertex_brush_draw',      label: 'Dessiner',    Icon: Pen,            color: '#7c8db5', group: 'add' },
  clay:      { labelKey: 'vertex_brush_clay',      label: 'Argile',      Icon: Layers,         color: '#e8824a', group: 'add' },
  layer:     { labelKey: 'vertex_brush_layer',     label: 'Couche',      Icon: SquareStack,    color: '#c8a24a', group: 'add' },
  inflate:   { labelKey: 'vertex_brush_inflate',   label: 'Gonfler',     Icon: Expand,         color: '#f8c291', group: 'add' },
  crease:    { labelKey: 'vertex_brush_crease',    label: 'Plisser',     Icon: Scissors,       color: '#cf6a87', group: 'add' },
  pinch:     { labelKey: 'vertex_brush_pinch',     label: 'Pincer',      Icon: Minimize2,      color: '#82ccdd', group: 'surface' },
  smooth:    { labelKey: 'vertex_brush_smooth',    label: 'Lisser',      Icon: Waves,          color: '#a8d8ea', group: 'surface' },
  flatten:   { labelKey: 'vertex_brush_flatten',   label: 'Aplatir',     Icon: Minus,          color: '#b8e994', group: 'surface' },
  scrape:    { labelKey: 'vertex_brush_scrape',    label: 'Racler',      Icon: Slice,          color: '#9fd3a8', group: 'surface' },
  fill:      { labelKey: 'vertex_brush_fill',      label: 'Combler',     Icon: PaintBucket,    color: '#7fc9b8', group: 'surface' },
  grab:      { labelKey: 'vertex_brush_grab',      label: 'Saisir',      Icon: Grab,           color: '#4fc3f7', group: 'deform' },
  snakehook: { labelKey: 'vertex_brush_snakehook', label: 'Crochet',     Icon: Spline,         color: '#6f9ff0', group: 'deform' },
  nudge:     { labelKey: 'vertex_brush_nudge',     label: 'Pousser',     Icon: MoveHorizontal, color: '#8fa7e8', group: 'deform' },
  twist:     { labelKey: 'vertex_brush_twist',     label: 'Tordre',      Icon: Tornado,        color: '#b48fe8', group: 'deform' },
}

// Built-in brushes: one per base + curated presets built on existing bases
// (exactly what user-made custom brushes are, showcasing the preset system).
export const BUILTIN_BRUSHES: BrushDef[] = [
  ...(Object.keys(BRUSH_META) as BrushBase[]).map<BrushDef>(base => ({
    id: base, base, builtin: true, settings: { ...DEFAULT_SETTINGS[base] },
  })),
  { id: 'preset-blob', base: 'inflate', builtin: true, name: 'Blob',
    settings: { ...DEFAULT_SETTINGS.inflate, falloff: 'sphere', strength: 0.6 } },
]

export const LS_CUSTOM   = 'kubuno:vertex:customBrushes'
export const LS_OVERRIDE = 'kubuno:vertex:brushSettings'
export const LS_SCULPT   = 'kubuno:vertex:sculptPrefs'
export function loadLS<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key)
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback
  } catch { return fallback }
}
export function loadLSArray<T>(key: string, fallback: T[]): T[] {
  try {
    const raw = localStorage.getItem(key)
    const v = raw ? JSON.parse(raw) : fallback
    return Array.isArray(v) ? v : fallback
  } catch { return fallback }
}

// Falloff curve icons - small custom SVG profiles (no lucide equivalent).
export const FALLOFF_PATHS: Record<FalloffKind, string> = {
  smooth:   'M1 3 C 5 3, 8 6, 15 13',
  sphere:   'M1 3 C 9 3.5, 13 6, 15 13',
  root:     'M1 3 C 3 8, 8 12, 15 13',
  sharp:    'M1 3 C 2 11, 6 13, 15 13',
  linear:   'M1 3 L 15 13',
  constant: 'M1 3 H 14 V 13',
}
export const FALLOFF_KINDS: FalloffKind[] = ['smooth', 'sphere', 'root', 'sharp', 'linear', 'constant']
export function FalloffIcon({ kind, color }: { kind: FalloffKind; color: string }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden>
      <path d={FALLOFF_PATHS[kind]} stroke={color} strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  )
}

export const brushDisplayName = (t: (k: string, o?: { defaultValue?: string }) => string, b: BrushDef) =>
  b.name ?? t(BRUSH_META[b.base].labelKey, { defaultValue: BRUSH_META[b.base].label })

// ── Vertex colors: init / brush ───────────────────────────────────────────────
// Ensures a `color` attribute (white by default → doesn't alter the material).
export function ensureColorAttr(geo: THREE.BufferGeometry): THREE.BufferAttribute {
  let attr = geo.getAttribute('color') as THREE.BufferAttribute | undefined
  if (!attr || attr.count !== geo.attributes.position.count) {
    const n = geo.attributes.position.count
    const arr = new Float32Array(n * 3).fill(1)
    attr = new THREE.BufferAttribute(arr, 3)
    geo.setAttribute('color', attr)
  }
  return attr
}

// Paints vertex colors within the brush radius (additive blend).
export function applyColorBrush(
  geo: THREE.BufferGeometry, worldMatrix: THREE.Matrix4, worldHit: THREE.Vector3,
  radius: number, rgb: [number, number, number], strength: number,
) {
  const pos = geo.attributes.position as THREE.BufferAttribute
  const col = ensureColorAttr(geo)
  const invMat = new THREE.Matrix4().copy(worldMatrix).invert()
  const scl = new THREE.Vector3()
  worldMatrix.decompose(new THREE.Vector3(), new THREE.Quaternion(), scl)
  const lr = radius / Math.max(scl.x, 0.001)
  const lh = worldHit.clone().applyMatrix4(invMat)
  for (let i = 0; i < pos.count; i++) {
    const dx = pos.getX(i) - lh.x, dy = pos.getY(i) - lh.y, dz = pos.getZ(i) - lh.z
    const d2 = dx * dx + dy * dy + dz * dz
    if (d2 >= lr * lr) continue
    const tt = Math.sqrt(d2) / lr
    const a = ((1 - tt * tt) ** 2) * strength
    col.setXYZ(i,
      col.getX(i) + (rgb[0] - col.getX(i)) * a,
      col.getY(i) + (rgb[1] - col.getY(i)) * a,
      col.getZ(i) + (rgb[2] - col.getZ(i)) * a)
  }
  col.needsUpdate = true
}

// Paints weights (scalar 0..1) into a parallel array.
export function applyWeightBrush(
  weights: Float32Array, geo: THREE.BufferGeometry, worldMatrix: THREE.Matrix4,
  worldHit: THREE.Vector3, radius: number, value: number, strength: number,
) {
  const pos = geo.attributes.position as THREE.BufferAttribute
  const invMat = new THREE.Matrix4().copy(worldMatrix).invert()
  const scl = new THREE.Vector3()
  worldMatrix.decompose(new THREE.Vector3(), new THREE.Quaternion(), scl)
  const lr = radius / Math.max(scl.x, 0.001)
  const lh = worldHit.clone().applyMatrix4(invMat)
  for (let i = 0; i < pos.count; i++) {
    const dx = pos.getX(i) - lh.x, dy = pos.getY(i) - lh.y, dz = pos.getZ(i) - lh.z
    const d2 = dx * dx + dy * dy + dz * dz
    if (d2 >= lr * lr) continue
    const tt = Math.sqrt(d2) / lr
    const a = ((1 - tt * tt) ** 2) * strength
    weights[i] += (value - weights[i]) * a
  }
}

// Blender-style weight ramp: blue(0) → cyan → green → yellow → red(1).
export function weightColor(w: number): [number, number, number] {
  const x = Math.max(0, Math.min(1, w))
  if (x < 0.25) return [0, x / 0.25, 1]
  if (x < 0.5)  return [0, 1, 1 - (x - 0.25) / 0.25]
  if (x < 0.75) return [(x - 0.5) / 0.25, 1, 0]
  return [1, 1 - (x - 0.75) / 0.25, 0]
}
export function writeWeightColors(geo: THREE.BufferGeometry, weights: Float32Array) {
  const col = ensureColorAttr(geo)
  for (let i = 0; i < weights.length; i++) {
    const [r, g, b] = weightColor(weights[i])
    col.setXYZ(i, r, g, b)
  }
  col.needsUpdate = true
}

// ── 3D cursor (ring on the surface) ───────────────────────────────────────────
