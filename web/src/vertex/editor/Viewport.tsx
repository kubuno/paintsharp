// Vertex editor: 3D viewport (selectable meshes, rigs, canvas).
import { useEffect, useRef, useState, useCallback, useMemo } from 'react'
import { ThreeEvent, useThree, useFrame } from '@react-three/fiber'
import { OrbitControls, Grid, GizmoHelper, GizmoViewport, TransformControls } from '@react-three/drei'
import * as THREE from 'three'
import { DynMesh, refineRegion, collapseRegion, compact, applyDab, beginStroke, captureGrab, buildAdjacency, collectRegion, buildVertexTris, updateRegionNormals, FALLOFFS, DRAG_BASES, DYNTOPO_BASES, type BrushBase, type StrokeState, type VertexTris } from '../vertexSculpt'
import { C, TransformMode, Mode, ActiveBrush, SymAxes, DyntopoOpts, ViewKind, EditElem, EditSel, EMPTY_SEL, PAINT_MODES, DEFAULT_OBJECT_COLOR } from './model'
import { MeshData, SceneObject, buildGeometry, roundArr, serializeMesh, ensureColorAttr, applyColorBrush, applyWeightBrush, writeWeightColors } from './helpers'

// Reads a mutable ref inside the render loop: hover moves cost ZERO React
// re-renders (the previous setState-per-pointermove re-rendered the whole page).
export interface CursorRef {
  point:  THREE.Vector3
  normal: THREE.Vector3
  has:    boolean
}
export function BrushCursor({
  cursorRef, radius, visible,
}: {
  cursorRef: React.MutableRefObject<CursorRef>
  radius:    number
  visible:   boolean
}) {
  const meshRef = useRef<THREE.Mesh>(null)
  const Z = useMemo(() => new THREE.Vector3(0, 0, 1), [])
  useFrame(() => {
    const m = meshRef.current
    if (!m) return
    const c = cursorRef.current
    const show = visible && c.has
    m.visible = show
    if (show) {
      m.position.copy(c.point)
      m.quaternion.setFromUnitVectors(Z, c.normal)
    }
  })
  return (
    <mesh ref={meshRef} visible={false} renderOrder={999}>
      <ringGeometry args={[radius * 0.88, radius, 48]} />
      <meshBasicMaterial color={C.accent} side={THREE.DoubleSide} transparent opacity={0.9} depthTest={false} />
    </mesh>
  )
}

// ── Selectable + sculptable/paintable mesh ────────────────────────────────────
export interface SelectableMeshProps {
  obj:                SceneObject
  selected:           boolean        // part of the multi-selection (highlight)
  active:             boolean        // last-selected object (carries the gizmo)
  mode:               Mode
  transformMode:      TransformMode
  brush:              ActiveBrush    // resolved sculpt brush (id + base + settings)
  brushRadius:        number         // paint modes (vertex/weight/texture)
  brushStrength:      number         // paint modes
  paintColor:         string
  paintWeight:        number
  snapping:           boolean        // gizmo snapping (grid / 15° / 0.1)
  transformSpace:     'world' | 'local'
  dyntopo:            DyntopoOpts
  onSelect:           (additive: boolean) => void
  onBeginEdit:        () => void      // record an undo snapshot before mutating
  onTransformStart:   () => void
  onTransformEnd:     () => void
  onCommit:           (patch: Partial<SceneObject>) => void
  onMeshCommit:       (mesh: MeshData, topologyChanged?: boolean) => void
  onCursorMove:       (pos: THREE.Vector3, normal: THREE.Vector3) => void
  onCursorClear:      () => void
  onObjectContextMenu: (e: MouseEvent) => void
  onSculptContextMenu: (e: MouseEvent) => void
  symAxes:            SymAxes
  wireframe:          boolean
  editElem:           EditElem
  // External Edit-Mode selection command (select all / none), sequenced.
  editAction:         { seq: number; kind: 'all' | 'none' } | null
}

export const TEX_SIZE = 1024

// Non-empty mirror sign combinations for the enabled symmetry axes
// (X+Y enabled → identity, -X, -Y, -XY).
export function mirrorCombosFor(symAxes: SymAxes): [number, number, number][] {
  const out: [number, number, number][] = [[1, 1, 1]]
  const axes: Array<[boolean, number]> = [[symAxes.x, 0], [symAxes.y, 1], [symAxes.z, 2]]
  for (const [on, i] of axes) {
    if (!on) continue
    for (const c of [...out]) {
      const n = [...c] as [number, number, number]
      n[i] = -n[i]
      out.push(n)
    }
  }
  return out
}

export function SelectableMesh({
  obj, selected, active, mode, transformMode,
  brush, brushRadius, brushStrength, paintColor, paintWeight,
  snapping, transformSpace, dyntopo,
  onSelect, onBeginEdit, onTransformStart, onTransformEnd, onCommit, onMeshCommit,
  onCursorMove, onCursorClear, onObjectContextMenu, onSculptContextMenu,
  symAxes, wireframe, editElem, editAction,
}: SelectableMeshProps) {
  const [meshNode, setMeshNode] = useState<THREE.Mesh | null>(null)
  const transformRef = useRef<any>(null)
  const geoRef       = useRef<THREE.BufferGeometry>(buildGeometry(obj))
  const baseRef      = useRef<Float32Array | null>(null)   // pristine positions (reset target)
  const isPainting   = useRef(false)
  const dirtyRef     = useRef(false)                        // geometry/paint changed this stroke
  const invertRef    = useRef(false)
  const lastHit      = useRef<THREE.Vector3 | null>(null)
  // Persistent paint data per mesh.
  const vColorsRef   = useRef<Float32Array | null>(null)   // vertex paint colors
  const weightsRef   = useRef<Float32Array | null>(null)   // weights 0..1 (weight paint)
  const meshSeenRef  = useRef<MeshData | undefined>(obj.mesh)
  const [texture, setTexture] = useState<THREE.CanvasTexture | null>(null)
  const texCtxRef    = useRef<CanvasRenderingContext2D | null>(null)
  // Edit Mode element selection (vertex/edge/face) + drag-grab bookkeeping.
  const [editSel, setEditSel] = useState<EditSel>(EMPTY_SEL)
  const editSelRef   = useRef<EditSel>(EMPTY_SEL)
  const editElemRef  = useRef<EditElem>(editElem)
  const downFace     = useRef<{ a: number; b: number; c: number; point: THREE.Vector3; shift: boolean } | null>(null)
  const editMoved    = useRef(false)
  useEffect(() => { editSelRef.current = editSel }, [editSel])
  useEffect(() => { editElemRef.current = editElem }, [editElem])
  // Clear the selection when the object changes or we leave Edit Mode.
  useEffect(() => { setEditSel(EMPTY_SEL); editSelRef.current = EMPTY_SEL }, [obj.id, mode])

  // External Edit-Mode command: select all vertices / clear the selection.
  const editActionSeen = useRef(editAction?.seq ?? 0)
  useEffect(() => {
    if (!editAction || editAction.seq === editActionSeen.current) return
    editActionSeen.current = editAction.seq
    if (!active || mode !== 'edit') return
    if (editAction.kind === 'none') {
      setEditSel(EMPTY_SEL); editSelRef.current = EMPTY_SEL
      return
    }
    const pos = geoRef.current.getAttribute('position') as THREE.BufferAttribute
    const all = Array.from({ length: pos.count }, (_, i) => i)
    const idx = geoRef.current.getIndex()
    const sel: EditSel = { v: all, e: [], f: idx ? Array.from(idx.array as ArrayLike<number>) : [] }
    setEditSel(sel); editSelRef.current = sel
  }, [editAction, active, mode])

  // Sculpt/paint strokes only land on the active object (Blender behaviour).
  const isPaintMode  = active && PAINT_MODES.includes(mode)

  // Applies saved (or pristine) geometry + paint buffers to the live geometry.
  const applyMeshState = useCallback((mesh?: MeshData) => {
    const geo = geoRef.current
    const pos = geo.attributes.position as THREE.BufferAttribute
    if (mesh?.positions && mesh.positions.length === pos.count * 3) {
      (pos.array as Float32Array).set(mesh.positions)
      pos.needsUpdate = true
      geo.computeVertexNormals()
    } else if (!mesh?.positions && baseRef.current) {
      (pos.array as Float32Array).set(baseRef.current)
      pos.needsUpdate = true
      geo.computeVertexNormals()
    }
    const n = pos.count
    const col = ensureColorAttr(geo)
    vColorsRef.current = mesh?.colors && mesh.colors.length === n * 3
      ? Float32Array.from(mesh.colors) : new Float32Array(n * 3).fill(1)
    weightsRef.current = mesh?.weights && mesh.weights.length === n
      ? Float32Array.from(mesh.weights) : new Float32Array(n)
    if (mode === 'weight_paint') writeWeightColors(geo, weightsRef.current)
    else { (col.array as Float32Array).set(vColorsRef.current); col.needsUpdate = true }
  }, [mode])

  // Mount: capture the pristine base and apply any saved mesh state.
  useEffect(() => {
    baseRef.current = Float32Array.from(geoRef.current.attributes.position.array as Float32Array)
    applyMeshState(obj.mesh)
    return () => { geoRef.current.dispose() }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // Reapply when the mesh payload changes externally (undo/redo) - not mid-stroke.
  useEffect(() => {
    if (meshSeenRef.current === obj.mesh) return
    meshSeenRef.current = obj.mesh
    if (isPainting.current) return
    applyMeshState(obj.mesh)
  }, [obj.mesh, applyMeshState])

  // Switch the displayed color buffer with the mode:
  //  - weight_paint → weight ramp ; otherwise → vertex-paint colors.
  useEffect(() => {
    const geo = geoRef.current
    const col = ensureColorAttr(geo)
    if (mode === 'weight_paint' && weightsRef.current) {
      writeWeightColors(geo, weightsRef.current)
    } else if (vColorsRef.current) {
      ;(col.array as Float32Array).set(vColorsRef.current)
      col.needsUpdate = true
    }
  }, [mode])

  // Lazily create the paintable texture on first entry into Texture Paint,
  // seeding it from any saved texture.
  useEffect(() => {
    if (mode !== 'texture_paint' || texture) return
    const cv = document.createElement('canvas')
    cv.width = cv.height = TEX_SIZE
    const cx = cv.getContext('2d')!
    const finalize = () => {
      texCtxRef.current = cx
      const tex = new THREE.CanvasTexture(cv)
      tex.colorSpace = THREE.SRGBColorSpace
      setTexture(tex)
    }
    if (obj.mesh?.texture) {
      const img = new Image()
      img.onload  = () => { cx.drawImage(img, 0, 0, TEX_SIZE, TEX_SIZE); finalize() }
      img.onerror = () => { cx.fillStyle = obj.color ?? DEFAULT_OBJECT_COLOR; cx.fillRect(0, 0, TEX_SIZE, TEX_SIZE); finalize() }
      img.src = obj.mesh.texture
    } else {
      cx.fillStyle = obj.color ?? DEFAULT_OBJECT_COLOR
      cx.fillRect(0, 0, TEX_SIZE, TEX_SIZE)
      finalize()
    }
  }, [mode, texture, obj.color, obj.mesh])

  // Disable OrbitControls during the gizmo and commit the transform.
  useEffect(() => {
    const ctrl = transformRef.current
    if (!ctrl || !active) return
    const handler = (e: { value: boolean }) => {
      if (e.value) { onBeginEdit(); onTransformStart(); return }
      onTransformEnd()
      if (meshNode) {
        const r = meshNode.rotation
        onCommit({
          position: [meshNode.position.x, meshNode.position.y, meshNode.position.z],
          rotation: [r.x, r.y, r.z],
          scale:    [meshNode.scale.x, meshNode.scale.y, meshNode.scale.z],
        })
      }
    }
    ctrl.addEventListener('dragging-changed', handler)
    return () => ctrl.removeEventListener('dragging-changed', handler)
  }, [active, onBeginEdit, onTransformStart, onTransformEnd, onCommit, meshNode])

  const handleClick = useCallback((e: ThreeEvent<MouseEvent>) => {
    if (obj.locked) return
    e.stopPropagation()
    onSelect(e.nativeEvent.shiftKey || e.nativeEvent.ctrlKey)
  }, [onSelect, obj.locked])

  // ── Sculpt stroke machinery (engine-driven, cf. vertexSculpt.ts) ─────────────
  const sculptRef = useRef<{
    state: StrokeState
    combos: { sign: [number, number, number]; grabbed: StrokeState['grabbed'] }[]
    dyn: DynMesh | null
    dynSynced: number                 // last DynMesh.version pushed into the geometry
    adjacency: Int32Array[] | null    // one-rings for the smooth brush
    v2t: VertexTris | null            // vertex→tris CSR (region normal updates)
    lastLocal: [number, number, number] | null
    attrsStripped: boolean            // color/uv dropped after the first topology change
  } | null>(null)
  const rmbMoved = useRef(false)      // RMB drag = inverted stroke; RMB click = context menu

  const mirrorCombos = useMemo(() => mirrorCombosFor(symAxes), [symAxes])
  const mulSign = (v: [number, number, number], s: [number, number, number]): [number, number, number] =>
    [v[0] * s[0], v[1] * s[1], v[2] * s[2]]
  // Pen pressure (mouse reports a constant → neutral 1.0 factor).
  const pressureOf = (e: ThreeEvent<PointerEvent>) => {
    const pe = e.nativeEvent as PointerEvent
    return pe.pointerType === 'pen' ? Math.max(0.05, pe.pressure || 0.5) : 1
  }
  // Shift held = temporary smooth (Blender standard), except on drag brushes.
  const effectiveBase = (e: ThreeEvent<PointerEvent>, base: BrushBase): BrushBase =>
    (e.nativeEvent as PointerEvent).shiftKey && !DRAG_BASES.includes(base) ? 'smooth' : base

  // Local radius: brush radius is in world units; the mesh may be scaled.
  const localRadiusOf = useCallback((worldRadius: number) => {
    if (!meshNode) return worldRadius
    const scl = new THREE.Vector3()
    meshNode.matrixWorld.decompose(new THREE.Vector3(), new THREE.Quaternion(), scl)
    return worldRadius / Math.max(scl.x, 0.001)
  }, [meshNode])

  // Lazily create the stroke's DynMesh and keep the live geometry in sync after
  // every topology change (position/index swapped in place, adjacency invalidated).
  const dyntopoPass = useCallback((hit: [number, number, number], localR: number) => {
    const s = sculptRef.current
    if (!s) return
    const geo = geoRef.current
    if (!s.dyn) {
      const attr = geo.attributes.position as THREE.BufferAttribute
      const idx = geo.getIndex()
      if (!idx) return                                     // non-indexed mesh: no dyntopo
      s.dyn = new DynMesh(Float32Array.from(attr.array as Float32Array), attr.count, idx.array as ArrayLike<number>, s.state.snapshot)
      s.dynSynced = 0
      // Point the live geometry at the DynMesh buffers right away so dabs stay visible.
      geo.setAttribute('position', new THREE.BufferAttribute(s.dyn.pos.subarray(0, s.dyn.count * 3), 3))
      s.state.snapshot = s.dyn.tracked!
    }
    const detail = Math.max(0.015, dyntopo.detail)
    refineRegion(s.dyn, hit, localR, detail, 2500)
    collapseRegion(s.dyn, hit, localR, detail * 0.45, 400)
    if (s.dyn.version !== s.dynSynced) {
      s.dynSynced = s.dyn.version
      if (!s.attrsStripped) {
        // Paint layers / UVs can't survive topology changes (Blender drops them too).
        geo.deleteAttribute('color')
        geo.deleteAttribute('uv')
        vColorsRef.current = null
        weightsRef.current = null
        s.attrsStripped = true
      }
      geo.deleteAttribute('normal')
      geo.setAttribute('position', new THREE.BufferAttribute(s.dyn.pos.subarray(0, s.dyn.count * 3), 3))
      geo.setIndex(new THREE.BufferAttribute(s.dyn.idx.subarray(0, s.dyn.idxCount), 1))
      s.state.snapshot = s.dyn.tracked!
      s.adjacency = null
      s.v2t = null
      geo.computeBoundingSphere()
    }
  }, [dyntopo.detail])

  // Emit one dab (and its mirrored twins) at a local-space hit. `candsByCombo`
  // holds the pre-collected candidate vertices per mirror combo (one O(V) scan
  // per pointer event instead of per dab).
  const emitDab = useCallback((
    base: BrushBase, hit: [number, number, number], normal: [number, number, number],
    delta: [number, number, number], localR: number, strength: number,
    candsByCombo?: (Uint32Array | null)[] | null,
  ) => {
    const s = sculptRef.current
    if (!s) return
    const geo = geoRef.current
    for (let c = 0; c < s.combos.length; c++) {
      const combo = s.combos[c]
      const mHit = mulSign(hit, combo.sign), mNor = mulSign(normal, combo.sign), mDelta = mulSign(delta, combo.sign)
      if (dyntopo.enabled && DYNTOPO_BASES.includes(base)) dyntopoPass(mHit, localR)
      const attr = geo.attributes.position as THREE.BufferAttribute
      const pos = (s.dyn ? s.dyn.pos : attr.array) as Float32Array
      const count = s.dyn ? s.dyn.count : attr.count
      if (base === 'smooth' && !s.adjacency) {
        const idx = geo.getIndex()
        s.adjacency = idx ? buildAdjacency(idx.array as ArrayLike<number>, count) : null
      }
      const norAttr = geo.getAttribute('normal') as THREE.BufferAttribute | undefined
      const shim: StrokeState = DRAG_BASES.includes(base)
        ? {
            ...s.state,
            grabbed: combo.grabbed,
            originHit: mulSign(s.state.originHit, combo.sign),
            originNormal: mulSign(s.state.originNormal, combo.sign),
            accum: mulSign(s.state.accum, combo.sign),
          }
        : s.state
      applyDab(pos, count, norAttr && norAttr.count === count ? norAttr.array as Float32Array : null, shim, {
        base, hit: mHit, normal: mNor, delta: mDelta,
        radius: localR, strength, invert: invertRef.current, falloff: brush.settings.falloff,
      }, s.adjacency, candsByCombo?.[c] ?? null)
    }
  }, [brush.settings.falloff, dyntopo.enabled, dyntopoPass])

  // Post-dab normals: recompute only around the moved vertices (full-mesh
  // computeVertexNormals per pointer event was the main sculpt bottleneck).
  const updateStrokeNormals = useCallback((moved: (ArrayLike<number> | null)[] | null, topoChanged: boolean) => {
    const s = sculptRef.current
    const geo = geoRef.current
    const attr = geo.attributes.position as THREE.BufferAttribute
    const idx = geo.getIndex()
    const norAttr = geo.getAttribute('normal') as THREE.BufferAttribute | undefined
    const lists = moved?.filter((m): m is ArrayLike<number> => !!m) ?? []
    if (!s || topoChanged || !idx || !norAttr || norAttr.count !== attr.count || !lists.length) {
      geo.computeVertexNormals()
      if (s) s.v2t = null
      return
    }
    if (!s.v2t) s.v2t = buildVertexTris(idx.array as ArrayLike<number>, attr.count)
    for (const m of lists) {
      updateRegionNormals(attr.array as Float32Array, norAttr.array as Float32Array, idx.array as ArrayLike<number>, s.v2t, m)
    }
    norAttr.needsUpdate = true
  }, [])

  // Sculpt pointer-down: snapshot the stroke, capture grab sets, first dab.
  const sculptDown = useCallback((e: ThreeEvent<PointerEvent>) => {
    if (!meshNode || !e.face) return
    const geo = geoRef.current
    const attr = geo.attributes.position as THREE.BufferAttribute
    const lp = meshNode.worldToLocal(e.point.clone())
    const ln = e.face.normal.clone().normalize()      // face normals are object-space
    const localR = localRadiusOf(brush.settings.radius)
    const state = beginStroke(attr.array as Float32Array, [lp.x, lp.y, lp.z], [ln.x, ln.y, ln.z])
    const combos = mirrorCombos.map(sign => ({ sign, grabbed: null as StrokeState['grabbed'] }))
    if (DRAG_BASES.includes(brush.base)) {
      for (const combo of combos) {
        const shim: StrokeState = { ...state, originHit: mulSign(state.originHit, combo.sign) }
        captureGrab(shim, attr.array as Float32Array, attr.count, localR, FALLOFFS[brush.settings.falloff])
        combo.grabbed = shim.grabbed
      }
    }
    sculptRef.current = {
      state, combos, dyn: null, dynSynced: 0, adjacency: null, v2t: null,
      lastLocal: [lp.x, lp.y, lp.z], attrsStripped: false,
    }
    state.lastDab = [lp.x, lp.y, lp.z]
    rmbMoved.current = false
    // LMB stamps immediately; RMB waits for a drag (an RMB click opens the menu).
    if (e.buttons !== 2 && !DRAG_BASES.includes(brush.base)) {
      const pr = pressureOf(e)
      emitDab(effectiveBase(e, brush.base), [lp.x, lp.y, lp.z], [ln.x, ln.y, ln.z], [0, 0, 0],
        localR * (brush.settings.pressureRadius ? Math.max(0.2, pr) : 1),
        brush.settings.strength * (brush.settings.pressureStrength ? pr : 1))
      dirtyRef.current = true
      attr.needsUpdate = true
      geo.computeVertexNormals()
    }
  }, [meshNode, brush, mirrorCombos, localRadiusOf, emitDab])

  // Sculpt pointer-move: spacing-regulated dab emission / continuous drags.
  const sculptMove = useCallback((e: ThreeEvent<PointerEvent>) => {
    const s = sculptRef.current
    if (!s || !meshNode) return
    const lp = meshNode.worldToLocal(e.point.clone())
    const cur: [number, number, number] = [lp.x, lp.y, lp.z]
    const ln: [number, number, number] = e.face
      ? [e.face.normal.x, e.face.normal.y, e.face.normal.z]
      : s.state.originNormal
    const pr = pressureOf(e)
    const localR = localRadiusOf(brush.settings.radius) * (brush.settings.pressureRadius ? Math.max(0.2, pr) : 1)
    const strength = brush.settings.strength * (brush.settings.pressureStrength ? pr : 1)
    const base = effectiveBase(e, brush.base)
    if ((e.buttons & 2) !== 0) rmbMoved.current = true

    // Candidate collection: one O(V) sweep per pointer event covering every dab
    // of the event (segment sphere), per mirror combo. Skipped when dyntopo may
    // change the topology mid-event (indices would go stale).
    const geo = geoRef.current
    const attr = geo.attributes.position as THREE.BufferAttribute
    const posArr = (s.dyn ? s.dyn.pos : attr.array) as Float32Array
    const posCount = s.dyn ? s.dyn.count : attr.count
    const usesDyntopo = dyntopo.enabled && DYNTOPO_BASES.includes(base) && !!geo.getIndex()
    const dynVersionBefore = s.dyn?.version ?? 0
    const collectAround = (center: [number, number, number], r: number): (Uint32Array | null)[] =>
      s.combos.map(combo => collectRegion(posArr, posCount, mulSign(center, combo.sign), r))

    if (DRAG_BASES.includes(base)) {
      s.state.accum = [
        cur[0] - s.state.originHit[0], cur[1] - s.state.originHit[1], cur[2] - s.state.originHit[2],
      ]
      const delta: [number, number, number] = s.lastLocal
        ? [cur[0] - s.lastLocal[0], cur[1] - s.lastLocal[1], cur[2] - s.lastLocal[2]]
        : [0, 0, 0]
      // Grab/twist displace their captured set; snakehook/nudge scan around the
      // current hit - give the latter a candidate region.
      const cands = (base === 'snakehook' || base === 'nudge')
        ? collectAround(cur, localR * 1.05)
        : null
      emitDab(base, cur, ln, delta, localR, strength, cands)
      // Moved vertices for the incremental normal update.
      const moved = (base === 'grab' || base === 'twist')
        ? s.combos.map(c => c.grabbed?.idx ?? null)
        : cands
      s.lastLocal = cur
      dirtyRef.current = true
      attr.needsUpdate = true
      updateStrokeNormals(moved, false)
      return
    }

    const step = brush.settings.spacing * localR
    const last = s.state.lastDab ?? cur
    const dx = cur[0] - last[0], dy = cur[1] - last[1], dz = cur[2] - last[2]
    const dist = Math.hypot(dx, dy, dz)
    if (dist < step && step > 1e-6) {
      s.lastLocal = cur
      return                       // nothing stamped: skip the normals update
    }
    const segCenter: [number, number, number] = [last[0] + dx / 2, last[1] + dy / 2, last[2] + dz / 2]
    const cands = usesDyntopo ? null : collectAround(segCenter, dist / 2 + localR * 1.15)
    if (step <= 1e-6) {
      emitDab(base, cur, ln, [0, 0, 0], localR, strength, cands)
      s.state.lastDab = cur
    } else {
      // Walk the segment, stamping evenly spaced dabs.
      const n = Math.min(Math.floor(dist / step), 24)
      for (let k = 1; k <= n; k++) {
        const f = (k * step) / dist
        emitDab(base, [last[0] + dx * f, last[1] + dy * f, last[2] + dz * f], ln, [0, 0, 0], localR, strength, cands)
      }
      const f = (n * step) / dist
      s.state.lastDab = [last[0] + dx * f, last[1] + dy * f, last[2] + dz * f]
    }
    s.lastLocal = cur
    dirtyRef.current = true
    const attrNow = geoRef.current.attributes.position as THREE.BufferAttribute
    attrNow.needsUpdate = true
    updateStrokeNormals(cands, (s.dyn?.version ?? 0) !== dynVersionBefore)
  }, [meshNode, brush, dyntopo.enabled, localRadiusOf, emitDab, updateStrokeNormals])

  // Commit a finished sculpt stroke (topology-aware).
  const sculptUp = useCallback(() => {
    const s = sculptRef.current
    sculptRef.current = null
    if (!s || !dirtyRef.current) return
    geoRef.current.computeBoundingSphere()
    if (s.dyn && s.dyn.version > 0) {
      const { positions, index } = compact(s.dyn)
      const mesh: MeshData = { positions: roundArr(positions), index: Array.from(index) }
      meshSeenRef.current = mesh
      onMeshCommit(mesh, true)
    } else {
      const mesh = serializeMesh(geoRef.current, obj.primType, vColorsRef.current, weightsRef.current, texCtxRef.current?.canvas ?? null, obj.mesh)
      meshSeenRef.current = mesh
      onMeshCommit(mesh, false)
    }
  }, [obj.primType, obj.mesh, onMeshCommit])

  // Applies one brush "dab" at the hovered point, per the current mode (paint
  // modes only; sculpt goes through sculptDown/sculptMove above).
  const stroke = useCallback((e: ThreeEvent<PointerEvent>, _wn: THREE.Vector3) => {
    if (!meshNode) return
    const M = meshNode.matrixWorld
    const cx = obj.position[0]
    const mirror = (p: THREE.Vector3) => new THREE.Vector3(2 * cx - p.x, p.y, p.z)
    const mirrorX = symAxes.x
    dirtyRef.current = true
    if (mode === 'vertex_paint' && vColorsRef.current) {
      const c = new THREE.Color(invertRef.current ? '#ffffff' : paintColor)
      applyColorBrush(geoRef.current, M, e.point, brushRadius, [c.r, c.g, c.b], brushStrength)
      if (mirrorX) applyColorBrush(geoRef.current, M, mirror(e.point), brushRadius, [c.r, c.g, c.b], brushStrength)
      ;(vColorsRef.current as Float32Array).set((geoRef.current.getAttribute('color') as THREE.BufferAttribute).array as Float32Array)
    } else if (mode === 'weight_paint' && weightsRef.current) {
      const val = invertRef.current ? 0 : paintWeight
      applyWeightBrush(weightsRef.current, geoRef.current, M, e.point, brushRadius, val, brushStrength)
      if (mirrorX) applyWeightBrush(weightsRef.current, geoRef.current, M, mirror(e.point), brushRadius, val, brushStrength)
      writeWeightColors(geoRef.current, weightsRef.current)
    } else if (mode === 'texture_paint' && e.uv && texCtxRef.current && texture) {
      const ctx2 = texCtxRef.current
      const px = e.uv.x * TEX_SIZE, py = (1 - e.uv.y) * TEX_SIZE
      const rad = Math.max(3, brushRadius * 90)
      const g = ctx2.createRadialGradient(px, py, 0, px, py, rad)
      const c = new THREE.Color(paintColor)
      const hex = `rgb(${Math.round(c.r*255)},${Math.round(c.g*255)},${Math.round(c.b*255)})`
      g.addColorStop(0, hex); g.addColorStop(1, `rgba(${Math.round(c.r*255)},${Math.round(c.g*255)},${Math.round(c.b*255)},0)`)
      ctx2.globalAlpha = Math.min(1, brushStrength)
      ctx2.fillStyle = g
      ctx2.beginPath(); ctx2.arc(px, py, rad, 0, Math.PI * 2); ctx2.fill()
      ctx2.globalAlpha = 1
      texture.needsUpdate = true
    }
  }, [meshNode, mode, brushRadius, brushStrength, symAxes.x, obj.position, paintColor, paintWeight, texture])

  // ── Edit Mode: pick the clicked element, building a fresh selection (or toggling
  // it with Shift). Vertex → nearest corner; Edge → nearest of the 3 face edges;
  // Face → the whole triangle. Edge/face entries drive the orange overlays.
  const pickEditElement = useCallback((face: { a: number; b: number; c: number; point: THREE.Vector3 }, shift: boolean) => {
    if (!meshNode) return
    const pos = geoRef.current.getAttribute('position') as THREE.BufferAttribute
    const world = (i: number) => new THREE.Vector3().fromBufferAttribute(pos, i).applyMatrix4(meshNode.matrixWorld)
    const corners = [face.a, face.b, face.c]
    let pick: EditSel
    if (editElemRef.current === 'vertex') {
      const nearest = corners.reduce((best, i) => world(i).distanceTo(face.point) < world(best).distanceTo(face.point) ? i : best, corners[0])
      pick = { v: [nearest], e: [], f: [] }
    } else if (editElemRef.current === 'edge') {
      const edges: [number, number][] = [[face.a, face.b], [face.b, face.c], [face.c, face.a]]
      const mid = (e: [number, number]) => world(e[0]).clone().add(world(e[1])).multiplyScalar(0.5)
      const ne = edges.reduce((best, e) => mid(e).distanceTo(face.point) < mid(best).distanceTo(face.point) ? e : best, edges[0])
      pick = { v: [ne[0], ne[1]], e: [ne[0], ne[1]], f: [] }
    } else {
      pick = { v: [face.a, face.b, face.c], e: [], f: [face.a, face.b, face.c] }
    }
    setEditSel(prev => {
      if (!shift) return pick
      // Toggle: drop the element if its first vertex is already selected, else add it.
      const has = pick.v.every(i => prev.v.includes(i))
      const next: EditSel = has
        ? { v: prev.v.filter(i => !pick.v.includes(i)), e: prev.e, f: prev.f }
        : { v: Array.from(new Set([...prev.v, ...pick.v])), e: [...prev.e, ...pick.e], f: [...prev.f, ...pick.f] }
      editSelRef.current = next
      return next
    })
    if (!shift) editSelRef.current = pick
  }, [meshNode])

  // Translate the selected vertices by a world-space delta (converted to local).
  const moveEditSelection = useCallback((worldFrom: THREE.Vector3, worldTo: THREE.Vector3) => {
    if (!meshNode) return
    const sel = editSelRef.current.v
    if (!sel.length) return
    const lf = meshNode.worldToLocal(worldFrom.clone())
    const lt = meshNode.worldToLocal(worldTo.clone())
    const d = lt.sub(lf)
    const pos = geoRef.current.getAttribute('position') as THREE.BufferAttribute
    const arr = pos.array as Float32Array
    for (const i of sel) { arr[i * 3] += d.x; arr[i * 3 + 1] += d.y; arr[i * 3 + 2] += d.z }
    pos.needsUpdate = true
    geoRef.current.computeVertexNormals()
    dirtyRef.current = true
  }, [meshNode])

  const handlePointerDown = useCallback((e: ThreeEvent<PointerEvent>) => {
    if (!isPaintMode || !meshNode || !e.face) return
    e.stopPropagation()
    if (mode === 'edit') {
      // Defer: a click (no drag) selects an element; a drag grabs the selection.
      isPainting.current = true
      editMoved.current  = false
      lastHit.current    = e.point.clone()
      downFace.current   = { a: e.face.a, b: e.face.b, c: e.face.c, point: e.point.clone(), shift: (e.nativeEvent as PointerEvent).shiftKey }
      return
    }
    onBeginEdit()                       // snapshot before the stroke modifies anything
    isPainting.current = true
    dirtyRef.current   = false
    // Invert with RMB (drag) or Ctrl (Blender-style).
    invertRef.current  = e.buttons === 2 || (e.nativeEvent as PointerEvent).ctrlKey
    lastHit.current    = e.point.clone()
    if (mode === 'sculpt') {
      sculptDown(e)
      return
    }
    const wn = e.face.normal.clone().transformDirection(meshNode.matrixWorld).normalize()
    stroke(e, wn)
  }, [isPaintMode, meshNode, mode, sculptDown, stroke, onBeginEdit])

  const handlePointerMove = useCallback((e: ThreeEvent<PointerEvent>) => {
    if (!meshNode) return
    if (mode === 'edit') {
      if (isPainting.current && lastHit.current && editSelRef.current.v.length) {
        e.stopPropagation()
        if (!editMoved.current) { editMoved.current = true; onBeginEdit() }   // record once, at grab start
        moveEditSelection(lastHit.current, e.point)
        lastHit.current = e.point.clone()
      }
      return
    }
    const wn = e.face
      ? e.face.normal.clone().transformDirection(meshNode.matrixWorld).normalize()
      : new THREE.Vector3(0, 1, 0)
    if (isPaintMode) onCursorMove(e.point, wn)
    if (!isPainting.current || !isPaintMode) return
    e.stopPropagation()
    if (mode === 'sculpt') {
      sculptMove(e)
      return
    }
    stroke(e, wn)
  }, [isPaintMode, meshNode, mode, onCursorMove, sculptMove, stroke])

  // Commit the deformed mesh / paint buffers into scene state when a stroke ends.
  const stopPainting = useCallback(() => {
    if (mode === 'edit') {
      const moved = editMoved.current && dirtyRef.current
      if (!editMoved.current && downFace.current) {
        pickEditElement(downFace.current, downFace.current.shift)   // click → select element
      } else if (moved) {
        const mesh = serializeMesh(geoRef.current, obj.primType, vColorsRef.current, weightsRef.current, texCtxRef.current?.canvas ?? null, obj.mesh)
        meshSeenRef.current = mesh
        onMeshCommit(mesh)
      }
      isPainting.current = false
      editMoved.current  = false
      downFace.current   = null
      lastHit.current    = null
      dirtyRef.current   = false
      return
    }
    const wasDirty = isPainting.current && dirtyRef.current
    isPainting.current = false
    lastHit.current = null
    if (mode === 'sculpt') {
      if (wasDirty) sculptUp()          // topology-aware commit
      else sculptRef.current = null
      dirtyRef.current = false
      return
    }
    if (wasDirty) {
      const mesh = serializeMesh(
        geoRef.current, obj.primType,
        vColorsRef.current, weightsRef.current,
        texCtxRef.current?.canvas ?? null, obj.mesh,
      )
      meshSeenRef.current = mesh        // avoid the reapply effect re-running on our own commit
      onMeshCommit(mesh)
    }
    dirtyRef.current = false
  }, [mode, obj.primType, obj.mesh, onMeshCommit, pickEditElement, sculptUp])

  const showVertexColors = mode === 'vertex_paint' || mode === 'weight_paint'

  // Edit-Mode highlight overlays - geometries share the live position buffer so
  // selected verts/edges/faces follow the mesh as it is grabbed.
  const editHighlight = useMemo(() => {
    if (mode !== 'edit') return null
    const posAttr = geoRef.current.getAttribute('position')
    const mk = (indices: number[]) => {
      const g = new THREE.BufferGeometry()
      g.setAttribute('position', posAttr)
      if (indices.length) g.setIndex(indices)
      g.setDrawRange(0, indices.length)
      return g
    }
    return { pts: mk(editSel.v), lines: mk(editSel.e), faces: mk(editSel.f) }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, editSel, meshNode])

  return (
    <>
      <mesh
        ref={setMeshNode}
        geometry={geoRef.current}
        position={obj.position}
        rotation={obj.rotation ?? [0, 0, 0]}
        scale={obj.scale ?? [1, 1, 1]}
        castShadow
        receiveShadow
        onClick={handleClick}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={stopPainting}
        onPointerLeave={() => { stopPainting(); onCursorClear() }}
        onContextMenu={(e) => {
          e.stopPropagation()
          // Object Mode: right-click opens the object context menu.
          if (mode === 'object' && !obj.locked) {
            e.nativeEvent.preventDefault()
            onObjectContextMenu(e.nativeEvent)
            return
          }
          // Sculpt: RMB drag inverts the stroke; a plain RMB click opens the
          // sculpt context menu (brush / dyntopo / symmetry quick access).
          if (mode === 'sculpt' && active) {
            e.nativeEvent.preventDefault()
            if (!rmbMoved.current) onSculptContextMenu(e.nativeEvent)
            return
          }
          // Other paint modes keep RMB for brush inversion (suppress the menu).
          if (PAINT_MODES.includes(mode)) e.nativeEvent.preventDefault()
        }}
      >
        <meshStandardMaterial
          key={`${obj.shadeFlat ? 'flat' : 'smooth'}:${(obj.opacity ?? 1) < 1 ? 'tr' : 'op'}`}
          color={showVertexColors ? '#ffffff' : (obj.color ?? DEFAULT_OBJECT_COLOR)}
          map={mode === 'texture_paint' ? texture : null}
          vertexColors={showVertexColors}
          roughness={obj.roughness ?? 0.45}
          metalness={obj.metalness ?? 0.15}
          flatShading={obj.shadeFlat ?? false}
          transparent={(obj.opacity ?? 1) < 1}
          opacity={obj.opacity ?? 1}
          side={THREE.DoubleSide}
          wireframe={wireframe || mode === 'edit'}
          emissive={selected && mode === 'object' ? C.accent : '#000000'}
          emissiveIntensity={selected && mode === 'object' ? (active ? 0.22 : 0.1) : 0}
        />
      </mesh>

      {/* Edit Mode: all vertices (Blender-style), shown only in vertex select. */}
      {active && mode === 'edit' && editElem === 'vertex' && (
        <points geometry={geoRef.current} position={obj.position} rotation={obj.rotation ?? [0,0,0]} scale={obj.scale ?? [1,1,1]}>
          {/* Screen-space (pixel) handles: constant, discreet size at any zoom / mesh density. */}
          <pointsMaterial size={4} color={C.accent} sizeAttenuation={false} depthTest={false} />
        </points>
      )}

      {/* Edit Mode: highlighted selection (orange) - points / edges / faces. */}
      {active && mode === 'edit' && editHighlight && (
        <group position={obj.position} rotation={obj.rotation ?? [0,0,0]} scale={obj.scale ?? [1,1,1]}>
          {editSel.f.length > 0 && (
            <mesh geometry={editHighlight.faces}>
              <meshBasicMaterial color="#ff8c2b" transparent opacity={0.4} side={THREE.DoubleSide} depthTest={false} />
            </mesh>
          )}
          {editSel.e.length > 0 && (
            <lineSegments geometry={editHighlight.lines}>
              <lineBasicMaterial color="#ff8c2b" depthTest={false} />
            </lineSegments>
          )}
          {editSel.v.length > 0 && (
            <points geometry={editHighlight.pts}>
              <pointsMaterial size={6} color="#ff8c2b" sizeAttenuation={false} depthTest={false} />
            </points>
          )}
        </group>
      )}

      {/* Transform gizmo (Object Mode, active object only). */}
      {active && mode === 'object' && !obj.locked && meshNode && (
        <TransformControls
          ref={transformRef} object={meshNode} mode={transformMode} size={0.8}
          space={transformSpace}
          translationSnap={snapping ? 0.25 : null}
          rotationSnap={snapping ? THREE.MathUtils.degToRad(15) : null}
          scaleSnap={snapping ? 0.1 : null}
        />
      )}
    </>
  )
}

// ── Container object: a proportional group. Rendered as a pickable translucent
// box + wireframe; its gizmo scales/moves/rotates the whole group, and the parent
// propagates that transform to every child (see commitTransform). ──────────────
export interface ContainerObjectProps {
  obj: SceneObject
  selected: boolean
  active: boolean
  mode: Mode
  transformMode: TransformMode
  snapping: boolean
  transformSpace: 'world' | 'local'
  onSelect: (additive: boolean) => void
  onBeginEdit: () => void
  onCommit: (patch: Partial<SceneObject>) => void
  onTransformStart: () => void
  onTransformEnd: () => void
  onObjectContextMenu: (e: MouseEvent) => void
}
export function ContainerObject({
  obj, selected, active, mode, transformMode, snapping, transformSpace,
  onSelect, onBeginEdit, onCommit, onTransformStart, onTransformEnd, onObjectContextMenu,
}: ContainerObjectProps) {
  const [node, setNode] = useState<THREE.Mesh | null>(null)
  const transformRef = useRef<any>(null)
  const edges = useMemo(() => new THREE.EdgesGeometry(new THREE.BoxGeometry(1, 1, 1)), [])

  useEffect(() => {
    const ctrl = transformRef.current
    if (!ctrl || !active) return
    const handler = (e: { value: boolean }) => {
      if (e.value) { onBeginEdit(); onTransformStart(); return }
      onTransformEnd()
      if (node) {
        const r = node.rotation
        onCommit({
          position: [node.position.x, node.position.y, node.position.z],
          rotation: [r.x, r.y, r.z],
          scale:    [node.scale.x, node.scale.y, node.scale.z],
        })
      }
    }
    ctrl.addEventListener('dragging-changed', handler)
    return () => ctrl.removeEventListener('dragging-changed', handler)
  }, [active, node, onBeginEdit, onTransformStart, onTransformEnd, onCommit])

  const canGizmo = active && mode === 'object' && !obj.locked
  return (
    <>
      <mesh
        ref={setNode}
        position={obj.position}
        rotation={obj.rotation ?? [0, 0, 0]}
        scale={obj.scale ?? [1, 1, 1]}
        onPointerDown={(e) => { if (mode === 'object' && !obj.locked) { e.stopPropagation(); onSelect(e.nativeEvent.shiftKey || e.nativeEvent.ctrlKey || e.nativeEvent.metaKey) } }}
        onContextMenu={(e) => { if (mode === 'object' && !obj.locked) { e.stopPropagation(); e.nativeEvent.preventDefault(); onObjectContextMenu(e.nativeEvent) } }}>
        <boxGeometry args={[1, 1, 1]} />
        <meshBasicMaterial color={C.accent} transparent opacity={selected ? 0.1 : 0.04} side={THREE.DoubleSide} depthWrite={false} />
      </mesh>
      <lineSegments geometry={edges} position={obj.position} rotation={obj.rotation ?? [0, 0, 0]} scale={obj.scale ?? [1, 1, 1]}>
        <lineBasicMaterial color={selected ? C.accent : '#8aa0c8'} transparent opacity={selected ? 1 : 0.6} />
      </lineSegments>
      {canGizmo && node && (
        <TransformControls
          ref={transformRef} object={node} mode={transformMode} size={0.9}
          space={transformSpace}
          translationSnap={snapping ? 0.25 : null}
          rotationSnap={snapping ? THREE.MathUtils.degToRad(15) : null}
          scaleSnap={snapping ? 0.1 : null}
        />
      )}
    </>
  )
}

// ── Focus rig: frames the selected object when the focus signal changes ────────
export function FocusRig({ signal, target }: { signal: number; target: [number, number, number] | null }) {
  const { controls, camera } = useThree() as any
  const prev = useRef(signal)
  useEffect(() => {
    if (signal === prev.current) return
    prev.current = signal
    if (!target || !controls) return
    const t = new THREE.Vector3(...target)
    const offset = camera.position.clone().sub(controls.target)
    const dist = Math.max(offset.length(), 0.001)
    offset.normalize().multiplyScalar(Math.min(dist, 5))
    controls.target.copy(t)
    camera.position.copy(t.clone().add(offset))
    controls.update?.()
  }, [signal, target, controls, camera])
  return null
}

// ── Camera view presets (front / right / top / iso), Blender numpad-style ──────
export function ViewPresetRig({ view }: { view: { seq: number; kind: ViewKind } | null }) {
  const { controls, camera } = useThree() as any
  const seen = useRef(view?.seq ?? 0)
  useEffect(() => {
    if (!view || view.seq === seen.current || !controls) return
    seen.current = view.seq
    const t: THREE.Vector3 = controls.target.clone()
    const dist = Math.max(camera.position.distanceTo(controls.target), 2)
    const dirs: Record<ViewKind, THREE.Vector3> = {
      front: new THREE.Vector3(0, 0, 1),
      right: new THREE.Vector3(1, 0, 0),
      top:   new THREE.Vector3(0, 1, 0.0001),
      iso:   new THREE.Vector3(1, 0.8, 1.2).normalize(),
    }
    camera.position.copy(t.clone().add(dirs[view.kind].clone().multiplyScalar(dist)))
    camera.lookAt(t)
    controls.update?.()
  }, [view, controls, camera])
  return null
}

// ── Ctrl+wheel zoom ────────────────────────────────────────────────────────────
// Ctrl+scroll (and trackpad pinch, which browsers report as ctrl+wheel) dollies
// the camera. Captured on the canvas parent BEFORE OrbitControls / the browser
// page-zoom see the event.
export function CtrlWheelZoom() {
  const { gl, camera, controls } = useThree() as any
  useEffect(() => {
    const parent = gl.domElement.parentElement as HTMLElement | null
    if (!parent) return
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return
      e.preventDefault()
      e.stopPropagation()
      const target: THREE.Vector3 = controls?.target ?? new THREE.Vector3()
      const offset = camera.position.clone().sub(target)
      const dist = THREE.MathUtils.clamp(offset.length() * Math.exp(e.deltaY * 0.002), 0.3, 100)
      offset.setLength(dist)
      camera.position.copy(target.clone().add(offset))
      controls?.update?.()
    }
    parent.addEventListener('wheel', onWheel, { passive: false, capture: true })
    return () => parent.removeEventListener('wheel', onWheel, { capture: true })
  }, [gl, camera, controls])
  return null
}

// ── 3D viewport ───────────────────────────────────────────────────────────────
export interface ViewportProps {
  objects:       SceneObject[]
  selectedIds:   string[]
  activeId:      string | null
  mode:          Mode
  transformMode: TransformMode
  brush:         ActiveBrush
  brushRadius:   number
  brushStrength: number
  paintColor:    string
  paintWeight:   number
  cursorRef:     React.MutableRefObject<CursorRef>
  focusSignal:   number
  viewSignal:    { seq: number; kind: ViewKind } | null
  snapping:      boolean
  transformSpace: 'world' | 'local'
  dyntopo:       DyntopoOpts
  showGrid:      boolean
  showShadows:   boolean
  onSelect:      (id: string | null, additive: boolean) => void
  onBeginEdit:   () => void
  onCommit:      (id: string, patch: Partial<SceneObject>) => void
  onMeshCommit:  (id: string, mesh: MeshData, topologyChanged?: boolean) => void
  onCursorMove:  (pos: THREE.Vector3, normal: THREE.Vector3) => void
  onCursorClear: () => void
  onObjectContextMenu: (id: string, e: MouseEvent) => void
  onSculptContextMenu: (e: MouseEvent) => void
  symAxes:       SymAxes
  wireframe:     boolean
  editElem:      EditElem
  editAction:    { seq: number; kind: 'all' | 'none' } | null
}

export function Viewport({
  objects, selectedIds, activeId, mode, transformMode,
  brush, brushRadius, brushStrength, paintColor, paintWeight,
  cursorRef, focusSignal, viewSignal,
  snapping, transformSpace, dyntopo, showGrid, showShadows,
  onSelect, onBeginEdit, onCommit, onMeshCommit, onCursorMove, onCursorClear,
  onObjectContextMenu, onSculptContextMenu, symAxes, wireframe, editElem, editAction,
}: ViewportProps) {
  const [orbitEnabled, setOrbitEnabled] = useState(true)
  const activeObj = objects.find(o => o.id === activeId) ?? null

  return (
    <>
      {/* Studio-style three-point lighting: key (with shadows), fill, rim. */}
      <ambientLight intensity={0.3} />
      <hemisphereLight args={['#b9c8e6', '#2a2f3a', 0.35]} />
      <directionalLight
        position={[5, 8, 5]} intensity={1.25}
        castShadow={showShadows}
        shadow-mapSize-width={1024} shadow-mapSize-height={1024}
        shadow-camera-near={0.5} shadow-camera-far={30}
        shadow-camera-left={-12} shadow-camera-right={12}
        shadow-camera-top={12} shadow-camera-bottom={-12}
        shadow-bias={-0.0002}
      />
      <directionalLight position={[-6, 3, -2]} intensity={0.35} color="#9db4ff" />
      <pointLight position={[-4, 4, -4]} intensity={0.5} color="#4fc3f7" />

      {/* Ground shadow catcher (invisible plane that only shows cast shadows). */}
      {showShadows && (
        <mesh rotation-x={-Math.PI / 2} position={[0, -0.002, 0]} receiveShadow>
          <planeGeometry args={[60, 60]} />
          <shadowMaterial transparent opacity={0.3} />
        </mesh>
      )}

      {showGrid && (
        <Grid
          args={[20, 20]} cellSize={1} cellThickness={0.5}
          cellColor="#1e3a5f" sectionSize={5} sectionThickness={1}
          sectionColor="#0f3460" fadeDistance={30} fadeStrength={1} infiniteGrid
        />
      )}

      {objects.filter(o => o.visible && o.primType === 'container').map((obj) => (
        <ContainerObject
          key={obj.id}
          obj={obj}
          selected={selectedIds.includes(obj.id)}
          active={obj.id === activeId}
          mode={mode}
          transformMode={transformMode}
          snapping={snapping}
          transformSpace={transformSpace}
          onSelect={(additive) => onSelect(obj.id, additive)}
          onBeginEdit={onBeginEdit}
          onCommit={(patch) => onCommit(obj.id, patch)}
          onTransformStart={() => setOrbitEnabled(false)}
          onTransformEnd={() => setOrbitEnabled(true)}
          onObjectContextMenu={(e) => onObjectContextMenu(obj.id, e)}
        />
      ))}

      {objects.filter(o => o.visible && o.primType !== 'container').map((obj) => (
        <SelectableMesh
          // Remount on topology change (subdivide/decimate/import) so geometry rebuilds;
          // a plain sculpt keeps the vertex count, so the key - and the mesh - stays put.
          key={`${obj.id}:${obj.primType}:${obj.mesh?.positions?.length ?? 0}:${obj.mesh?.index?.length ?? 0}`}
          obj={obj}
          selected={selectedIds.includes(obj.id)}
          active={obj.id === activeId}
          mode={mode}
          transformMode={transformMode}
          brush={brush}
          brushRadius={brushRadius}
          brushStrength={brushStrength}
          paintColor={paintColor}
          paintWeight={paintWeight}
          snapping={snapping}
          transformSpace={transformSpace}
          dyntopo={dyntopo}
          onSelect={(additive) => onSelect(obj.id, additive)}
          onBeginEdit={onBeginEdit}
          onCommit={(patch) => onCommit(obj.id, patch)}
          onMeshCommit={(mesh, topo) => onMeshCommit(obj.id, mesh, topo)}
          onTransformStart={() => setOrbitEnabled(false)}
          onTransformEnd={() => setOrbitEnabled(true)}
          onCursorMove={onCursorMove}
          onCursorClear={onCursorClear}
          onObjectContextMenu={(e) => onObjectContextMenu(obj.id, e)}
          onSculptContextMenu={onSculptContextMenu}
          symAxes={symAxes}
          wireframe={wireframe}
          editElem={editElem}
          editAction={editAction}
        />
      ))}

      <BrushCursor
        cursorRef={cursorRef}
        radius={mode === 'sculpt' ? brush.settings.radius : brushRadius}
        visible={PAINT_MODES.includes(mode) && mode !== 'edit' && !!activeId}
      />

      <FocusRig signal={focusSignal} target={activeObj?.position ?? null} />
      <ViewPresetRig view={viewSignal} />
      <CtrlWheelZoom />

      {/* Orbit: Object Mode uses the default LMB-rotate. Edit Mode frees the LMB
          for select/grab and orbits with the middle button (Blender-style).
          Wheel zoom stays available everywhere. */}
      <OrbitControls makeDefault
        enableRotate={orbitEnabled && (mode === 'object' || mode === 'edit')}
        enablePan={mode === 'object' || mode === 'edit'}
        mouseButtons={mode === 'edit'
          ? { LEFT: undefined as any, MIDDLE: THREE.MOUSE.ROTATE, RIGHT: THREE.MOUSE.PAN }
          : undefined} />

      <GizmoHelper alignment="bottom-right" margin={[72, 72]}>
        <GizmoViewport axisColors={['#ff3333', '#33ff33', '#3333ff']} labelColor="white" />
      </GizmoHelper>
    </>
  )
}
