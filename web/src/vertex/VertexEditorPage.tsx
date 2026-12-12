import { useEffect, useRef, useState, useCallback, useMemo } from 'react'
import { useTranslation } from 'react-i18next'
import { useParams, useNavigate } from 'react-router-dom'
import { useDebouncedAutosave } from '../shared/useAutosave'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Canvas } from '@react-three/fiber'
import * as THREE from 'three'
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { Box, Circle, Minus, Grid3x3, Triangle, Undo2, Redo2, Download, Upload, Crosshair, Star, Magnet, Globe, Network } from 'lucide-react'
import { RangeSlider } from '@ui'
import { prompt } from '@kubuno/sdk'
import { paintsharpApi } from '../api'
import { EditorShell, DockArea, ColorField, paintsharpMenus, useContextMenu, type CtxItem, type DockController } from '../ui'
import { applySavedPositions, bakeWorldGeometry, bakeRotationScale, booleanGeometries, flipGeometryNormals, geometryToCenteredMesh, groundOffset, joinGeometries, weldGeometry, type BooleanOp } from './vertexOps'
import { floodRefine, type BrushDef, type BrushSettings } from './vertexSculpt'
import { C, TransformMode, Mode, PrimType, ActiveBrush, SymAxes, DyntopoOpts, ViewKind, EditElem, PAINT_MODES, OBJECT_PALETTE } from './editor/model'
import { composeMatrix, collectDescendants, MeshData, SceneObject, buildGeometry, objStats, roundArr, geometryToMeshData, subdivideGeometry, decimateGeometry, BUILTIN_BRUSHES, LS_CUSTOM, LS_OVERRIDE, LS_SCULPT, loadLS, loadLSArray, brushDisplayName } from './editor/helpers'
import { CursorRef, Viewport } from './editor/Viewport'
import { OutlinerPanel, PropertiesPanel, SculptPanel, ToolbarLeft, MODE_LIST, ModeDropdown, primCatalog, AddObjectButton } from './editor/Panels'
import { buildExportGroup, importMeshFile } from './editor/sceneIO'

// ── Main Vertex page ──────────────────────────────────────────────────────────
export default function VertexEditorPage() {
  const { t } = useTranslation('paintsharp')
  const { id }   = useParams<{ id: string }>()
  const navigate = useNavigate()

  const [mode,          setMode]          = useState<Mode>('object')
  const [editElem,      setEditElem]      = useState<EditElem>('vertex')
  const [transformMode, setTransformMode] = useState<TransformMode>('translate')
  const [brushRadius,   setBrushRadius]   = useState(0.55)    // paint modes only
  const [brushStrength, setBrushStrength] = useState(0.5)     // paint modes only
  const [paintColor,    setPaintColor]    = useState('#e8543a')
  const [paintWeight,   setPaintWeight]   = useState(1)
  const [wireframe,     setWireframe]     = useState(false)

  const dockCtrl = useRef<DockController | null>(null)
  // Surface the matching tool panel when a mode is entered (brush panel in
  // sculpt/paint modes) so each mode presents its own options.
  useEffect(() => {
    const c = dockCtrl.current
    if (!c) return
    if (mode === 'sculpt') { c.open('brush'); c.activate('brush') }
  }, [mode])

  // ── Sculpt: brush library (custom brushes + per-brush settings, persisted) ────
  const [activeBrushId, setActiveBrushId] = useState('clay')
  const [customBrushes, setCustomBrushes] = useState<BrushDef[]>(() => loadLSArray<BrushDef>(LS_CUSTOM, []))
  const [brushOverrides, setBrushOverrides] = useState<Record<string, Partial<BrushSettings>>>(() => loadLS(LS_OVERRIDE, {}))
  useEffect(() => { try { localStorage.setItem(LS_CUSTOM, JSON.stringify(customBrushes)) } catch { /* quota */ } }, [customBrushes])
  useEffect(() => { try { localStorage.setItem(LS_OVERRIDE, JSON.stringify(brushOverrides)) } catch { /* quota */ } }, [brushOverrides])
  const brushes = useMemo<BrushDef[]>(() => [...BUILTIN_BRUSHES, ...customBrushes], [customBrushes])
  const settingsFor = useCallback((bid: string): BrushSettings => {
    const def = brushes.find(b => b.id === bid) ?? BUILTIN_BRUSHES[0]
    return { ...def.settings, ...brushOverrides[bid] }
  }, [brushes, brushOverrides])
  const patchBrush = useCallback((bid: string, patch: Partial<BrushSettings>) => {
    setBrushOverrides(prev => ({ ...prev, [bid]: { ...prev[bid], ...patch } }))
  }, [])
  const resetBrush = useCallback((bid: string) => {
    setBrushOverrides(prev => {
      const next = { ...prev }
      delete next[bid]
      return next
    })
  }, [])
  const activeBrush = useMemo<ActiveBrush>(() => {
    const def = brushes.find(b => b.id === activeBrushId) ?? BUILTIN_BRUSHES[0]
    return { id: def.id, base: def.base, settings: settingsFor(def.id) }
  }, [brushes, activeBrushId, settingsFor])

  // ── Sculpt: symmetry + dyntopo (persisted preferences) ────────────────────────
  const [symAxes, setSymAxes] = useState<SymAxes>(() => {
    const p = loadLS(LS_SCULPT, { symX: false, symY: false, symZ: false })
    return { x: !!p.symX, y: !!p.symY, z: !!p.symZ }
  })
  const [dyntopo, setDyntopo] = useState<DyntopoOpts>(() => {
    const p = loadLS(LS_SCULPT, { dyntopo: false, detail: 0.08 })
    return { enabled: !!p.dyntopo, detail: typeof p.detail === 'number' ? p.detail : 0.08 }
  })
  useEffect(() => {
    try {
      localStorage.setItem(LS_SCULPT, JSON.stringify({
        symX: symAxes.x, symY: symAxes.y, symZ: symAxes.z,
        dyntopo: dyntopo.enabled, detail: dyntopo.detail,
      }))
    } catch { /* quota */ }
  }, [symAxes, dyntopo])
  const [snapping,      setSnapping]      = useState(false)
  const [transformSpace, setTransformSpace] = useState<'world' | 'local'>('world')
  const [showGrid,      setShowGrid]      = useState(true)
  const [showShadows,   setShowShadows]   = useState(true)
  const [showStats,     setShowStats]     = useState(true)
  const [selectedIds,   setSelectedIds]   = useState<string[]>([])
  // Brush-cursor position: a mutable ref consumed by the render loop - hover
  // pointermoves must NOT re-render the page (that alone caused visible lag).
  const cursorRef = useRef<CursorRef>({ point: new THREE.Vector3(), normal: new THREE.Vector3(0, 0, 1), has: false })
  const [focusSignal,   setFocusSignal]   = useState(0)
  const [viewSignal,    setViewSignal]    = useState<{ seq: number; kind: ViewKind } | null>(null)
  const [editAction,    setEditAction]    = useState<{ seq: number; kind: 'all' | 'none' } | null>(null)
  const [ready,         setReady]         = useState(false)   // scene loaded → autosave armed
  const [objects,       setObjects]       = useState<SceneObject[]>([
    { id: 'default-0', name: t('vertex_prim_sphere'), primType: 'sphere', visible: true, position: [0, 0.8, 0] },
  ])
  const fileInputRef = useRef<HTMLInputElement>(null)

  const { data: scene, isLoading } = useQuery({
    queryKey: ['paintsharp-scene', id],
    queryFn:  () => id ? paintsharpApi.getScene(id).then(r => r.data) : null,
    enabled:  !!id,
  })

  const qc = useQueryClient()

  // ── Undo / redo history ──────────────────────────────────────────────────────
  const objectsRef = useRef(objects)
  useEffect(() => { objectsRef.current = objects }, [objects])
  const past   = useRef<SceneObject[][]>([])
  const future = useRef<SceneObject[][]>([])
  const [, bumpHist] = useState(0)
  const HIST_CAP = 50

  // Snapshots are SHALLOW: scene mutations never write into existing objects
  // (every commit rebuilds the changed entry), so history can share references.
  // structuredClone here deep-copied megabytes of mesh data at EVERY stroke
  // start - the single biggest sculpt hitch.
  const record = useCallback(() => {
    past.current.push([...objectsRef.current])
    if (past.current.length > HIST_CAP) past.current.shift()
    future.current = []
    bumpHist(v => v + 1)
  }, [])

  const undo = useCallback(() => {
    if (!past.current.length) return
    future.current.push([...objectsRef.current])
    const prev = past.current.pop()!
    setObjects(prev)
    setSelectedIds(ids => ids.filter(s => prev.some(o => o.id === s)))
    bumpHist(v => v + 1)
  }, [])

  const redo = useCallback(() => {
    if (!future.current.length) return
    past.current.push([...objectsRef.current])
    const next = future.current.pop()!
    setObjects(next)
    setSelectedIds(ids => ids.filter(s => next.some(o => o.id === s)))
    bumpHist(v => v + 1)
  }, [])

  // ── Load the persisted scene once per id ─────────────────────────────────────
  const loadedRef = useRef<string | null>(null)
  useEffect(() => {
    if (!id || loadedRef.current === id) return
    if (isLoading) return
    loadedRef.current = id
    const sj = scene?.scene_json as { objects?: SceneObject[] } | undefined
    if (sj?.objects && Array.isArray(sj.objects) && sj.objects.length) {
      setObjects(sj.objects)
      setSelectedIds([])
    }
    past.current = []
    future.current = []
    setReady(true)
  }, [id, scene, isLoading])

  // ── Editable title (standard WorkspaceShell) - synced from the scene ──────────
  const [titleDraft, setTitleDraft] = useState('')
  useEffect(() => { if (scene?.title != null) setTitleDraft(scene.title) }, [scene?.title])
  const renameMut = useMutation({
    mutationFn: (title: string) => paintsharpApi.updateScene(id!, { title }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['paintsharp-scene', id] }) },
  })
  const starMut = useMutation({
    mutationFn: (is_starred: boolean) => paintsharpApi.updateScene(id!, { is_starred }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['paintsharp-scene', id] }) },
  })
  const trashMut = useMutation({
    mutationFn: () => paintsharpApi.trashScene(id!),
    onSuccess: () => { navigate('/paintsharp') },
  })
  const commitTitle = () => {
    const v = titleDraft.trim()
    if (v && v !== scene?.title) renameMut.mutate(v)
    else if (!v && scene?.title) setTitleDraft(scene.title)
  }

  // Approximate poly counts for the scene summary.
  const countStats = useCallback((objs: SceneObject[]) => {
    let v = 0, f = 0
    for (const o of objs) {
      const g = buildGeometry(o)
      v += g.attributes.position.count
      const idx = g.getIndex()
      f += idx ? idx.count / 3 : g.attributes.position.count / 3
      g.dispose()
    }
    return { v: Math.round(v), f: Math.round(f) }
  }, [])

  const saveMut = useMutation({
    mutationFn: async (sceneJson: { objects: SceneObject[] }) => {
      if (!id) return
      const { v, f } = countStats(sceneJson.objects)
      await paintsharpApi.updateScene(id, {
        scene_json:   sceneJson,
        vertex_count: v,
        face_count:   f,
      })
    },
  })

  const activeId    = selectedIds.length ? selectedIds[selectedIds.length - 1] : null
  const selectedObj = objects.find(o => o.id === activeId) ?? null
  const ctx = useContextMenu()
  const selectedIdsRef = useRef(selectedIds)
  useEffect(() => { selectedIdsRef.current = selectedIds }, [selectedIds])

  // ── Object selection (multi) ──────────────────────────────────────────────────
  const selectObject = useCallback((id: string | null, additive = false) => {
    if (id === null) { setSelectedIds([]); return }
    setSelectedIds(prev => {
      if (!additive) return [id]
      // Additive toggle; a re-clicked object becomes the active one (moves last).
      return prev.includes(id) ? prev.filter(x => x !== id) : [...prev, id]
    })
  }, [])

  const selectAll    = useCallback(() => setSelectedIds(objectsRef.current.filter(o => o.visible && !o.locked).map(o => o.id)), [])
  const selectNone   = useCallback(() => setSelectedIds([]), [])
  const invertSelect = useCallback(() => {
    setSelectedIds(prev => objectsRef.current.filter(o => o.visible && !o.locked && !prev.includes(o.id)).map(o => o.id))
  }, [])

  const addObject = useCallback((primType: PrimType) => {
    const labels: Record<PrimType, string> = {
      box:       t('vertex_prim_box'),
      sphere:    t('vertex_prim_sphere'),
      cylinder:  t('vertex_prim_cylinder'),
      torus:     t('vertex_prim_torus'),
      cone:      t('vertex_prim_cone',      { defaultValue: 'Cône' }),
      plane:     t('vertex_prim_plane',     { defaultValue: 'Plan' }),
      icosphere: t('vertex_prim_icosphere', { defaultValue: 'Icosphère' }),
      capsule:   t('vertex_prim_capsule',   { defaultValue: 'Capsule' }),
      torusknot: t('vertex_prim_torusknot', { defaultValue: 'Nœud torique' }),
      custom:    t('vertex_prim_custom',    { defaultValue: 'Maillage' }),
      container: t('vertex_container',       { defaultValue: 'Conteneur' }),
    }
    record()
    const newObj: SceneObject = {
      id:       `obj-${Date.now()}`,
      name:     labels[primType],
      primType,
      visible:  true,
      position: [(Math.random() - 0.5) * 4, 0.8, (Math.random() - 0.5) * 4],
      color:    OBJECT_PALETTE[objectsRef.current.length % OBJECT_PALETTE.length],
    }
    setObjects(prev => [...prev, newObj])
    setSelectedIds([newObj.id])
  }, [t, record])

  const toggleVisibility = useCallback((tid: string) => {
    record()
    setObjects(prev => prev.map(o => o.id === tid ? { ...o, visible: !o.visible } : o))
  }, [record])

  // Object ops target the whole selection (or a single explicit id).
  const targetIds = useCallback((tid?: string) => {
    const sel = selectedIdsRef.current
    return tid && !sel.includes(tid) ? [tid] : (sel.length ? sel : (tid ? [tid] : []))
  }, [])

  const deleteObjects = useCallback((tid?: string) => {
    const ids = targetIds(tid)
    if (!ids.length) return
    record()
    setObjects(prev => prev.filter(o => !ids.includes(o.id)))
    setSelectedIds(prev => prev.filter(s => !ids.includes(s)))
  }, [record, targetIds])

  const duplicateObjects = useCallback((tid?: string) => {
    const ids = targetIds(tid)
    if (!ids.length) return
    record()
    setObjects(prev => {
      const copies: SceneObject[] = []
      for (const id of ids) {
        const src = prev.find(o => o.id === id)
        if (!src) continue
        // Shallow copy: the shared mesh payload is immutable (sculpting the
        // copy commits a fresh MeshData), so no deep clone is needed.
        copies.push({
          ...src,
          id:   `obj-${Date.now()}-${copies.length}`,
          name: `${src.name} copy`,
          position: [src.position[0] + 0.6, src.position[1], src.position[2] + 0.6],
        })
      }
      if (copies.length) setSelectedIds(copies.map(c => c.id))
      return [...prev, ...copies]
    })
  }, [record, targetIds])

  const hideSelected = useCallback(() => {
    const ids = targetIds()
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => ids.includes(o.id) ? { ...o, visible: false } : o))
    setSelectedIds([])
  }, [record, targetIds])

  const showAll = useCallback(() => {
    record()
    setObjects(prev => prev.map(o => o.visible ? o : { ...o, visible: true }))
  }, [record])

  // Property/transform edits (record an undo step first). Rapid successive edits
  // of the same property (slider drags, typing) coalesce into one undo step -
  // otherwise a single drag would flood the history with full-scene snapshots.
  const lastEditRef = useRef<{ key: string; at: number }>({ key: '', at: 0 })
  const updateObject = useCallback((tid: string | null, patch: Partial<SceneObject>) => {
    if (!tid) return
    const key = `${tid}:${Object.keys(patch).join(',')}`
    const now = performance.now()
    if (key !== lastEditRef.current.key || now - lastEditRef.current.at > 1200) record()
    lastEditRef.current = { key, at: now }
    setObjects(prev => prev.map(o => o.id === tid ? { ...o, ...patch } : o))
  }, [record])

  // Patch every selected object (shading, lock…).
  const updateSelected = useCallback((patch: Partial<SceneObject>, tid?: string) => {
    const ids = targetIds(tid)
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => ids.includes(o.id) ? { ...o, ...patch } : o))
  }, [record, targetIds])

  // Transform gizmo commit - the snapshot was already taken on drag start.
  // A translation of the active object drags the rest of the selection along.
  const commitTransform = useCallback((tid: string, patch: Partial<SceneObject>) => {
    const all = objectsRef.current
    const old = all.find(o => o.id === tid)
    // Container: carry every descendant along with the group's transform change
    // (proportional resize + reposition + rotation) via a delta matrix.
    if (old && old.primType === 'container' && (patch.position || patch.rotation || patch.scale)) {
      const M0 = composeMatrix(old.position, old.rotation, old.scale)
      const M1 = composeMatrix(patch.position ?? old.position, patch.rotation ?? old.rotation, patch.scale ?? old.scale)
      const delta = M1.clone().multiply(M0.clone().invert())
      const desc = collectDescendants(tid, all)
      const p = new THREE.Vector3(), q = new THREE.Quaternion(), s = new THREE.Vector3()
      setObjects(prev => prev.map(o => {
        if (o.id === tid) return { ...o, ...patch }
        if (!desc.has(o.id)) return o
        composeMatrix(o.position, o.rotation, o.scale).premultiply(delta).decompose(p, q, s)
        const e = new THREE.Euler().setFromQuaternion(q)
        return { ...o, position: [p.x, p.y, p.z], rotation: [e.x, e.y, e.z], scale: [s.x, s.y, s.z] }
      }))
      return
    }
    const sel = selectedIdsRef.current
    const delta: [number, number, number] | null = (old && patch.position && sel.length > 1 && sel.includes(tid))
      ? [patch.position[0] - old.position[0], patch.position[1] - old.position[1], patch.position[2] - old.position[2]]
      : null
    setObjects(prev => prev.map(o => {
      if (o.id === tid) return { ...o, ...patch }
      if (delta && sel.includes(o.id)) {
        return { ...o, position: [o.position[0] + delta[0], o.position[1] + delta[1], o.position[2] + delta[2]] }
      }
      return o
    }))
  }, [])

  // ── Containers (proportional groups) ─────────────────────────────────────────
  // Wrap the selection in a container sized to its world bounding box. Resizing /
  // moving / rotating the container then carries the children (see commitTransform).
  const groupSelected = useCallback(() => {
    const ids = selectedIdsRef.current.filter(id => {
      const o = objectsRef.current.find(x => x.id === id)
      return o && o.primType !== 'container' && !o.parentId
    })
    if (!ids.length) return
    const box = new THREE.Box3()
    const tmp = new THREE.Box3()
    for (const id of ids) {
      const o = objectsRef.current.find(x => x.id === id)!
      const geo = buildGeometry(o)
      applySavedPositions(geo, o.mesh)
      geo.computeBoundingBox()
      if (geo.boundingBox) { tmp.copy(geo.boundingBox).applyMatrix4(composeMatrix(o.position, o.rotation, o.scale)); box.union(tmp) }
      geo.dispose()
    }
    if (box.isEmpty()) return
    const c = box.getCenter(new THREE.Vector3())
    const s = box.getSize(new THREE.Vector3())
    const pad = 1.06
    record()
    const container: SceneObject = {
      id: `obj-${Date.now()}`,
      name: t('vertex_container', { defaultValue: 'Conteneur' }),
      primType: 'container', visible: true,
      position: [c.x, c.y, c.z],
      scale: [Math.max(0.3, s.x) * pad, Math.max(0.3, s.y) * pad, Math.max(0.3, s.z) * pad],
    }
    setObjects(prev => [...prev, container].map(o => ids.includes(o.id) ? { ...o, parentId: container.id } : o))
    setSelectedIds([container.id])
  }, [record, t])

  // Dissolve the selected container(s): free the children, drop the container.
  const ungroupSelected = useCallback(() => {
    const containers = selectedIdsRef.current.filter(id => objectsRef.current.find(x => x.id === id)?.primType === 'container')
    if (!containers.length) return
    record()
    setObjects(prev => prev
      .map(o => o.parentId && containers.includes(o.parentId) ? { ...o, parentId: undefined } : o)
      .filter(o => !containers.includes(o.id)))
    setSelectedIds([])
  }, [record])

  // ── Object operations (mirror / ground / transforms) ─────────────────────────
  const mirrorSelected = useCallback((axis: 0 | 1 | 2) => {
    const ids = targetIds()
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => {
      if (!ids.includes(o.id)) return o
      const s = [...(o.scale ?? [1, 1, 1])] as [number, number, number]
      s[axis] = -s[axis]
      return { ...o, scale: s }
    }))
  }, [record, targetIds])

  const snapSelectedToGround = useCallback(() => {
    const ids = targetIds()
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => {
      if (!ids.includes(o.id)) return o
      const geo = buildGeometry(o)
      applySavedPositions(geo, o.mesh)
      const dy = groundOffset(geo, o)
      geo.dispose()
      return { ...o, position: [o.position[0], o.position[1] + dy, o.position[2]] }
    }))
  }, [record, targetIds])

  const resetTransforms = useCallback(() => {
    const ids = targetIds()
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => ids.includes(o.id)
      ? { ...o, position: [0, o.position[1], 0], rotation: undefined, scale: undefined }
      : o))
  }, [record, targetIds])

  // Bake rotation + scale into the geometry (object becomes 'custom').
  const applyTransforms = useCallback(() => {
    const ids = targetIds()
    if (!ids.length) return
    record()
    setObjects(prev => prev.map(o => {
      if (!ids.includes(o.id)) return o
      const hasRot   = o.rotation && o.rotation.some(v => v !== 0)
      const hasScale = o.scale && o.scale.some(v => v !== 1)
      if (!hasRot && !hasScale) return o
      const geo = buildGeometry(o)
      applySavedPositions(geo, o.mesh)
      const baked = bakeRotationScale(geo, o)
      geo.dispose()
      const { mesh, center } = geometryToCenteredMesh(baked)
      baked.dispose()
      return {
        ...o, primType: 'custom' as PrimType, mesh: mesh as MeshData,
        position: [o.position[0] + center[0], o.position[1] + center[1], o.position[2] + center[2]],
        rotation: undefined, scale: undefined,
      }
    }))
  }, [record, targetIds])

  // ── Merge: join & CSG booleans ────────────────────────────────────────────────
  // Builds world-baked geometries for the given ids (deformations included).
  const bakedSelection = useCallback((ids: string[]) => {
    const geos: THREE.BufferGeometry[] = []
    for (const id of ids) {
      const o = objectsRef.current.find(x => x.id === id)
      if (!o) continue
      const geo = buildGeometry(o)
      applySavedPositions(geo, o.mesh)
      geos.push(bakeWorldGeometry(geo, o))
      geo.dispose()
    }
    return geos
  }, [])

  // Replace the selection with one fused object (keeps the active object's look).
  const replaceSelectionWith = useCallback((ids: string[], mesh: MeshData, center: [number, number, number], name: string) => {
    record()
    const activeSrc = objectsRef.current.find(o => o.id === ids[ids.length - 1])
    const fused: SceneObject = {
      id: `obj-${Date.now()}`,
      name,
      primType: 'custom',
      visible: true,
      position: center,
      color:     activeSrc?.color,
      roughness: activeSrc?.roughness,
      metalness: activeSrc?.metalness,
      shadeFlat: activeSrc?.shadeFlat,
      mesh,
    }
    setObjects(prev => [...prev.filter(o => !ids.includes(o.id)), fused])
    setSelectedIds([fused.id])
  }, [record])

  const joinSelected = useCallback(() => {
    const ids = selectedIdsRef.current
    if (ids.length < 2) return
    const geos = bakedSelection(ids)
    try {
      const { mesh, center } = joinGeometries(geos)
      const name = objectsRef.current.find(o => o.id === ids[ids.length - 1])?.name ?? 'Join'
      replaceSelectionWith(ids, mesh as MeshData, center, name)
    } catch (err) {
      console.error('Vertex join failed', err)
    } finally {
      geos.forEach(g => g.dispose())
    }
  }, [bakedSelection, replaceSelectionWith])

  const booleanSelected = useCallback(async (op: BooleanOp) => {
    const ids = selectedIdsRef.current
    if (ids.length < 2) return
    // Blender-like: the ACTIVE object (last selected) is the primary operand.
    const ordered = [ids[ids.length - 1], ...ids.slice(0, -1)]
    const geos = bakedSelection(ordered)
    try {
      const { mesh, center } = await booleanGeometries(geos, op)
      const names: Record<BooleanOp, string> = {
        union:      t('vertex_bool_union',     { defaultValue: 'Union' }),
        difference: t('vertex_bool_difference', { defaultValue: 'Différence' }),
        intersect:  t('vertex_bool_intersect', { defaultValue: 'Intersection' }),
      }
      replaceSelectionWith(ids, mesh as MeshData, center, names[op])
    } catch (err) {
      console.error('Vertex boolean failed', err)
    } finally {
      geos.forEach(g => g.dispose())
    }
  }, [bakedSelection, replaceSelectionWith, t])

  // Sculpt/paint stroke commit - snapshot already taken on pointer-down.
  // A dyntopo stroke changes the topology: the object bakes into a custom mesh.
  const commitMesh = useCallback((tid: string, mesh: MeshData, topologyChanged?: boolean) => {
    setObjects(prev => prev.map(o => o.id === tid
      ? (topologyChanged ? { ...o, primType: 'custom', mesh } : { ...o, mesh })
      : o))
  }, [])

  // ── Custom brushes (create from an existing one / rename / delete) ───────────
  const createBrush = useCallback(async (fromId: string) => {
    const src = brushes.find(b => b.id === fromId) ?? BUILTIN_BRUSHES[0]
    const name = await prompt({
      title: t('vertex_brush_new', { defaultValue: 'Nouveau pinceau à partir de l’actif' }),
      message: t('vertex_brush_name', { defaultValue: 'Nom du pinceau' }),
      defaultValue: `${brushDisplayName(t, src)} 2`,
    })
    if (!name?.trim()) return
    const nb: BrushDef = {
      id: `custom-${Date.now()}`,
      base: src.base,
      builtin: false,
      name: name.trim(),
      settings: { ...settingsFor(fromId) },      // inherit the source's live settings
    }
    setCustomBrushes(prev => [...prev, nb])
    setActiveBrushId(nb.id)
  }, [brushes, settingsFor, t])

  const renameBrush = useCallback(async (bid: string) => {
    const b = customBrushes.find(x => x.id === bid)
    if (!b) return
    const name = await prompt({
      title: t('vertex_brush_rename', { defaultValue: 'Renommer' }),
      message: t('vertex_brush_name', { defaultValue: 'Nom du pinceau' }),
      defaultValue: b.name ?? '',
    })
    if (!name?.trim()) return
    setCustomBrushes(prev => prev.map(x => x.id === bid ? { ...x, name: name.trim() } : x))
  }, [customBrushes, t])

  const deleteBrush = useCallback((bid: string) => {
    setCustomBrushes(prev => prev.filter(x => x.id !== bid))
    setBrushOverrides(prev => {
      const next = { ...prev }
      delete next[bid]
      return next
    })
    setActiveBrushId(cur => cur === bid ? 'clay' : cur)
  }, [])

  // ── Dyntopo: uniform detail over the whole active mesh ("flood fill") ─────────
  const floodDetail = useCallback((tid?: string) => {
    const targetId = tid ?? (selectedIdsRef.current.length ? selectedIdsRef.current[selectedIdsRef.current.length - 1] : null)
    if (!targetId) return
    const obj = objectsRef.current.find(o => o.id === targetId)
    if (!obj) return
    const src = buildGeometry(obj)
    applySavedPositions(src, obj.mesh)
    try {
      const welded = src.getIndex() ? src : mergeVertices(src)
      const attr = welded.attributes.position as THREE.BufferAttribute
      const idx = welded.getIndex()
      if (!idx) return
      const r = floodRefine(attr.array as Float32Array, attr.count, idx.array as ArrayLike<number>, Math.max(0.015, dyntopo.detail))
      if (!r.splits) return
      record()
      const mesh: MeshData = { positions: roundArr(r.positions), index: Array.from(r.index) }
      setObjects(prev => prev.map(o => o.id === targetId ? { ...o, primType: 'custom', mesh } : o))
    } finally {
      src.dispose()
    }
  }, [dyntopo.detail, record])

  // Mesh modifiers: rebuild topology, baking the object into a custom mesh. Paint
  // buffers (colors/weights/texture) are dropped since the vertex set changes.
  const remesh = useCallback(async (tid: string, op: 'subdivide' | 'decimate' | 'weld' | 'flip') => {
    const obj = objectsRef.current.find(o => o.id === tid)
    if (!obj) return
    const src = buildGeometry(obj)
    // buildGeometry yields the pristine primitive; re-apply any sculpted positions
    // so the modifier operates on the deformed mesh, not the original shape.
    applySavedPositions(src, obj.mesh)
    try {
      const out = op === 'subdivide' ? await subdivideGeometry(src)
        : op === 'decimate'          ? await decimateGeometry(src, 0.4)
        : op === 'weld'              ? weldGeometry(src)
        :                              flipGeometryNormals(src)
      const mesh = geometryToMeshData(out)
      out.dispose()
      record()
      setObjects(prev => prev.map(o => o.id === tid ? { ...o, primType: 'custom', mesh } : o))
    } catch (err) {
      console.error('Vertex remesh failed', err)
    } finally {
      src.dispose()
    }
  }, [record])

  // Run a remesh op on every selected object.
  const remeshSelected = useCallback((op: 'subdivide' | 'decimate' | 'weld' | 'flip') => {
    for (const id of selectedIdsRef.current) void remesh(id, op)
  }, [remesh])

  const handleCursorMove = useCallback((pos: THREE.Vector3, normal: THREE.Vector3) => {
    const c = cursorRef.current
    c.point.copy(pos)
    c.normal.copy(normal).normalize()
    c.has = true
  }, [])

  const handleCursorClear = useCallback(() => {
    cursorRef.current.has = false
  }, [])

  // ── Mesh import / export ─────────────────────────────────────────────────────
  const download = useCallback((data: BlobPart, mime: string, ext: string) => {
    const blob = new Blob([data], { type: mime })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `${(scene?.title || 'vertex')}${ext}`
    a.click()
    URL.revokeObjectURL(url)
  }, [scene?.title])

  const exportMesh = useCallback(async (format: 'obj' | 'stl' | 'gltf') => {
    const group = buildExportGroup(objectsRef.current)
    if (format === 'obj') {
      const mod = await import('three/examples/jsm/exporters/OBJExporter.js')
      download(new mod.OBJExporter().parse(group), 'text/plain', '.obj')
    } else if (format === 'stl') {
      const mod = await import('three/examples/jsm/exporters/STLExporter.js')
      download(new mod.STLExporter().parse(group), 'model/stl', '.stl')
    } else {
      const mod = await import('three/examples/jsm/exporters/GLTFExporter.js')
      new mod.GLTFExporter().parse(group, (res: any) => {
        download(JSON.stringify(res), 'model/gltf+json', '.gltf')
      }, () => {}, {})
    }
  }, [download])

  const handleImportFile = useCallback(async (file: File) => {
    try {
      const objs = await importMeshFile(file)
      if (!objs.length) return
      record()
      setObjects(prev => [...prev, ...objs])
      setSelectedIds(objs.map(o => o.id))
    } catch (err) {
      console.error('Vertex import failed', err)
    }
  }, [record])

  // ── Keyboard shortcuts (Blender-style) ───────────────────────────────────────
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = document.activeElement as HTMLElement | null
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)) return
      const ctrlKey = e.ctrlKey || e.metaKey
      const k = e.key.toLowerCase()
      if (ctrlKey) {
        if (k === 'z') { e.preventDefault(); e.shiftKey ? redo() : undo() }
        else if (k === 'y') { e.preventDefault(); redo() }
        else if (k === 'd') { e.preventDefault(); duplicateObjects() }
        else if (k === 'j') { e.preventDefault(); joinSelected() }
        else if (k === 'g') { e.preventDefault(); e.shiftKey ? ungroupSelected() : groupSelected() }
        else if (k === 'i') { e.preventDefault(); if (mode === 'object') invertSelect() }
        else if (k === 's') { e.preventDefault(); saveMut.mutate({ objects: objectsRef.current }) }
        return
      }
      // Blender numpad views: 1 front · 3 right · 7 top · 5 iso.
      if (e.code === 'Numpad1' || e.code === 'Numpad3' || e.code === 'Numpad7' || e.code === 'Numpad5') {
        const kind: ViewKind = e.code === 'Numpad1' ? 'front' : e.code === 'Numpad3' ? 'right' : e.code === 'Numpad7' ? 'top' : 'iso'
        setViewSignal(s => ({ seq: (s?.seq ?? 0) + 1, kind }))
        return
      }
      // In Edit Mode, 1/2/3 pick the select element (Blender), not the top-level mode.
      if (mode === 'edit' && (e.key === '1' || e.key === '2' || e.key === '3')) {
        setEditElem(e.key === '1' ? 'vertex' : e.key === '2' ? 'edge' : 'face')
        return
      }
      // Select all / none: object selection in Object Mode, vertices in Edit Mode.
      if (k === 'a') {
        e.preventDefault()
        if (mode === 'edit') setEditAction(s => ({ seq: (s?.seq ?? 0) + 1, kind: e.altKey ? 'none' : 'all' }))
        else e.altKey ? selectNone() : selectAll()
        return
      }
      if (k === 'h') {
        e.altKey ? showAll() : hideSelected()
        return
      }
      // Sculpt: [ ] adjust the active brush radius, { } its strength, D dyntopo.
      if (mode === 'sculpt') {
        if (e.key === '[' || e.key === ']') {
          const cur = settingsFor(activeBrushId).radius
          patchBrush(activeBrushId, { radius: Math.min(3, Math.max(0.05, e.key === '[' ? cur / 1.15 : cur * 1.15)) })
          return
        }
        if (e.key === '{' || e.key === '}') {
          const cur = settingsFor(activeBrushId).strength
          patchBrush(activeBrushId, { strength: Math.min(1, Math.max(0.02, e.key === '{' ? cur - 0.1 : cur + 0.1)) })
          return
        }
        if (k === 'd' && !e.shiftKey) {
          setDyntopo(v => ({ ...v, enabled: !v.enabled }))
          return
        }
      }
      switch (e.key) {
        case 'g': setMode('object'); setTransformMode('translate'); break
        case 'r': setMode('object'); setTransformMode('rotate'); break
        case 's': setMode('object'); setTransformMode('scale'); break
        case 'Tab': e.preventDefault(); setMode(m => m === 'edit' ? 'object' : 'edit'); break
        case 'D': if (e.shiftKey) duplicateObjects(); break
        case 'x': case 'Delete': deleteObjects(); break
        case 'm': setSymAxes(v => ({ ...v, x: !v.x })); break
        case 'z': setWireframe(v => !v); break
        case 'f': setFocusSignal(s => s + 1); break
        case '1': setMode('object'); break
        case '2': setMode('edit'); break
        case '3': setMode('sculpt'); break
        case '4': setMode('vertex_paint'); break
        case '5': setMode('weight_paint'); break
        case '6': setMode('texture_paint'); break
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [mode, undo, redo, duplicateObjects, deleteObjects, joinSelected, groupSelected, ungroupSelected, invertSelect, selectAll, selectNone, hideSelected, showAll, saveMut, activeBrushId, settingsFor, patchBrush])

  // Autosave (debounced) - armed only once the scene has loaded.
  useDebouncedAutosave(objects, ready && !!id, (d) => saveMut.mutate({ objects: d }))

  // Live scene / selection statistics (cheap: cached per-primitive topology).
  const sceneStats = useMemo(() => {
    let v = 0, f = 0
    for (const o of objects.filter(x => x.visible)) { const s = objStats(o); v += s.v; f += s.f }
    return { v, f }
  }, [objects])
  const selStats = useMemo(() => {
    if (!selectedIds.length) return null
    let v = 0, f = 0
    for (const o of objects.filter(x => selectedIds.includes(x.id))) { const s = objStats(o); v += s.v; f += s.f }
    return { v, f }
  }, [objects, selectedIds])

  if (isLoading) {
    return (
      <div className="flex items-center justify-center h-full" style={{ background: C.bg }}>
        <p style={{ color: C.textDim }} className="text-sm">{t('common_loading')}</p>
      </div>
    )
  }

  // Shared object context menu (outliner rows + viewport right-click).
  const objectCtxItems = (obj: SceneObject): CtxItem[] => {
    const multi = selectedIds.includes(obj.id) && selectedIds.length > 1
    const items: CtxItem[] = [
      { label: t('apex_duplicate'),     onClick: () => duplicateObjects(obj.id), shortcut: 'Ctrl+D' },
      { label: obj.visible ? t('vertex_ctx_hide') : t('vertex_ctx_show'), onClick: () => toggleVisibility(obj.id) },
      'sep',
    ]
    if (obj.primType === 'container') {
      items.push({ label: t('vertex_ungroup', { defaultValue: 'Dégrouper le conteneur' }), onClick: ungroupSelected, shortcut: 'Ctrl+Maj+G' }, 'sep')
    } else {
      items.push({ label: t('vertex_group', { defaultValue: 'Grouper dans un conteneur' }), onClick: groupSelected, shortcut: 'Ctrl+G' }, 'sep')
    }
    if (multi) {
      items.push(
        { label: t('vertex_join', { defaultValue: 'Joindre' }), onClick: joinSelected, shortcut: 'Ctrl+J' },
        { label: `${t('vertex_bool_union',      { defaultValue: 'Union' })} (CSG)`,        onClick: () => void booleanSelected('union') },
        { label: `${t('vertex_bool_difference', { defaultValue: 'Différence' })} (CSG)`,   onClick: () => void booleanSelected('difference') },
        { label: `${t('vertex_bool_intersect',  { defaultValue: 'Intersection' })} (CSG)`, onClick: () => void booleanSelected('intersect') },
        'sep',
      )
    }
    items.push(
      { label: t('vertex_snap_ground',    { defaultValue: 'Poser au sol' }),         onClick: snapSelectedToGround },
      { label: t('vertex_shade_smooth',   { defaultValue: 'Ombrage lisse' }),        onClick: () => updateSelected({ shadeFlat: false }, obj.id) },
      { label: t('vertex_shade_flat_full', { defaultValue: 'Ombrage plat' }),        onClick: () => updateSelected({ shadeFlat: true }, obj.id) },
      'sep',
      { label: t('apex_delete_element'), onClick: () => deleteObjects(obj.id), danger: true, shortcut: 'Suppr' },
    )
    return items
  }

  const onRowContextMenu = (e: React.MouseEvent, obj: SceneObject) => {
    if (!selectedIds.includes(obj.id)) setSelectedIds([obj.id])
    ctx.open(e, objectCtxItems(obj))
  }

  // Right-click on a mesh in the viewport (Object Mode).
  const onViewportObjectMenu = (oid: string, e: MouseEvent) => {
    const obj = objects.find(o => o.id === oid)
    if (!obj) return
    if (!selectedIds.includes(oid)) setSelectedIds([oid])
    ctx.open({ preventDefault: () => {}, clientX: e.clientX, clientY: e.clientY }, objectCtxItems(obj))
  }

  // Right-click on the empty viewport background: quick "add" menu (Object Mode),
  // sculpt quick menu in Sculpt Mode, nothing in the other paint modes.
  const onViewportBackgroundMenu = (e: React.MouseEvent) => {
    if (e.defaultPrevented) return   // a mesh already opened its own menu
    if (mode === 'sculpt') { e.preventDefault(); openSculptMenu(e.clientX, e.clientY); return }
    if (PAINT_MODES.includes(mode)) { e.preventDefault(); return }
    ctx.open(e, [
      ...primCatalog(t).map<CtxItem>(p => ({ label: `${t('vertex_add_label')} ${p.label}`, onClick: () => addObject(p.type) })),
      'sep',
      { label: t('vertex_import', { defaultValue: 'Importer un maillage…' }), onClick: () => fileInputRef.current?.click() },
    ])
  }

  // Sculpt context menu (RMB click without dragging): quick brush pick + toggles.
  const openSculptMenu = (x: number, y: number) => {
    const items: CtxItem[] = [
      ...brushes.map<CtxItem>(b => ({
        label: `${b.id === activeBrushId ? '✓ ' : ''}${brushDisplayName(t, b)}`,
        onClick: () => setActiveBrushId(b.id),
      })),
      'sep',
      { label: `${dyntopo.enabled ? '✓ ' : ''}Dyntopo`, shortcut: 'D', onClick: () => setDyntopo(v => ({ ...v, enabled: !v.enabled })) },
      { label: t('vertex_dyntopo_flood', { defaultValue: 'Détail uniforme (tout le maillage)' }), onClick: () => floodDetail() },
      'sep',
      { label: `${symAxes.x ? '✓ ' : ''}${t('vertex_symmetry')} X`, shortcut: 'M', onClick: () => setSymAxes(v => ({ ...v, x: !v.x })) },
      { label: `${symAxes.y ? '✓ ' : ''}${t('vertex_symmetry')} Y`, onClick: () => setSymAxes(v => ({ ...v, y: !v.y })) },
      { label: `${symAxes.z ? '✓ ' : ''}${t('vertex_symmetry')} Z`, onClick: () => setSymAxes(v => ({ ...v, z: !v.z })) },
      'sep',
      { label: t('vertex_brush_new', { defaultValue: 'Nouveau pinceau à partir de l’actif' }), onClick: () => void createBrush(activeBrushId) },
    ]
    ctx.open({ preventDefault: () => {}, clientX: x, clientY: y }, items)
  }
  const onSculptContextMenu = (e: MouseEvent) => openSculptMenu(e.clientX, e.clientY)

  const vertexPanels = {
    outliner: { label: t('vertex_outliner_title'), render: () => (
      <OutlinerPanel objects={objects} selectedIds={selectedIds} activeId={activeId}
        onSelect={(oid, additive) => selectObject(oid, additive)}
        onToggle={toggleVisibility} onDelete={(oid) => deleteObjects(oid)}
        onRename={(oid, name) => updateObject(oid, { name })}
        onRowContextMenu={onRowContextMenu} />
    ) },
    properties: { label: t('vertex_properties_title'), render: () => (
      <PropertiesPanel selected={selectedObj} stats={selectedObj ? objStats(selectedObj) : null}
        onPatch={p => updateObject(activeId, p)}
        onSubdivide={() => activeId && remesh(activeId, 'subdivide')}
        onDecimate={() => activeId && remesh(activeId, 'decimate')}
        onWeld={() => activeId && remesh(activeId, 'weld')}
        onFlipNormals={() => activeId && remesh(activeId, 'flip')} />
    ) },
    brush: { label: t('vertex_sculpt_panel', { defaultValue: 'Sculpture' }), render: () => (
      <SculptPanel
        brushes={brushes}
        activeBrushId={activeBrushId}
        settingsFor={settingsFor}
        onSelectBrush={setActiveBrushId}
        onPatchBrush={patchBrush}
        onCreateBrush={(fid) => void createBrush(fid)}
        onRenameBrush={(bid) => void renameBrush(bid)}
        onDeleteBrush={deleteBrush}
        onResetBrush={resetBrush}
        symAxes={symAxes}
        onSymAxes={setSymAxes}
        dyntopo={dyntopo}
        onDyntopo={setDyntopo}
        onFloodDetail={() => floodDetail()}
        canFlood={!!activeId}
      />
    ) },
  }

  const canUndo = past.current.length > 0
  const canRedo = future.current.length > 0

  return (
    <EditorShell theme={C}
      chromeless
      topbarHeight={64}
      onBack={() => navigate('/paintsharp')}
      title={titleDraft}
      onTitleChange={setTitleDraft}
      onTitleCommit={commitTitle}
      titlePlaceholder={t('common_untitled', { defaultValue: 'Sans titre' })}
      subtitle="Vertex"
      titleActions={(
        <button
          onClick={() => starMut.mutate(!scene?.is_starred)}
          title={scene?.is_starred ? t('vertex_unstar', { defaultValue: 'Retirer des favoris' }) : t('vertex_star', { defaultValue: 'Ajouter aux favoris' })}
          className="p-1.5 rounded hover:bg-white/10 flex-shrink-0 transition-colors"
          style={{ color: scene?.is_starred ? '#f9ab00' : C.textDim }}>
          <Star size={15} fill={scene?.is_starred ? 'currentColor' : 'none'} />
        </button>
      )}
      onDelete={() => trashMut.mutate()}
      deleteTitle={t('vertex_move_to_trash', { defaultValue: 'Mettre à la corbeille' })}
      deleteConfirm={{
        title: t('vertex_delete_confirm_title', { defaultValue: 'Supprimer cette scène ?' }),
        message: t('vertex_delete_confirm_msg', { defaultValue: 'La scène sera déplacée dans la corbeille.' }),
        confirmLabel: t('common_delete', { defaultValue: 'Supprimer' }),
        variant: 'danger',
      }}
      menus={paintsharpMenus(t, {
        onSave:  () => saveMut.mutate({ objects }),
        onClose: () => navigate('/paintsharp'),
        onUndo:  undo,
        onRedo:  redo,
        canUndo,
        canRedo,
        onExport: () => exportMesh('obj'),
        exportLabel: t('vertex_export_obj', { defaultValue: 'Exporter en OBJ' }),
        extraMenus: [{
          label: t('vertex_menu_add', { defaultValue: 'Ajouter' }),
          items: [
            ...primCatalog(t).map(p => ({ label: p.label, onClick: () => addObject(p.type) })),
            'sep' as const,
            { label: t('vertex_import', { defaultValue: 'Importer un maillage…' }), onClick: () => fileInputRef.current?.click() },
          ],
        }, {
          label: t('vertex_menu_select', { defaultValue: 'Sélection' }),
          items: [
            { label: t('vertex_select_all',    { defaultValue: 'Tout sélectionner' }), shortcut: 'A',
              onClick: () => mode === 'edit' ? setEditAction(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'all' })) : selectAll() },
            { label: t('vertex_select_none',   { defaultValue: 'Tout désélectionner' }), shortcut: 'Alt+A',
              onClick: () => mode === 'edit' ? setEditAction(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'none' })) : selectNone() },
            { label: t('vertex_select_invert', { defaultValue: 'Inverser la sélection' }), shortcut: 'Ctrl+I',
              onClick: invertSelect, disabled: mode === 'edit' },
          ],
        }, {
          label: t('vertex_menu_object', { defaultValue: 'Objet' }),
          items: [
            { label: t('apex_duplicate'), onClick: () => duplicateObjects(), disabled: !selectedIds.length, shortcut: 'Ctrl+D' },
            { label: t('vertex_ctx_hide'), onClick: hideSelected, disabled: !selectedIds.length, shortcut: 'H' },
            { label: t('vertex_show_all', { defaultValue: 'Tout afficher' }), onClick: showAll, shortcut: 'Alt+H' },
            'sep',
            { label: t('vertex_group', { defaultValue: 'Grouper dans un conteneur' }), onClick: groupSelected, disabled: !selectedIds.length, shortcut: 'Ctrl+G' },
            { label: t('vertex_ungroup', { defaultValue: 'Dégrouper le conteneur' }), onClick: ungroupSelected, disabled: !selectedIds.some(id => objects.find(o => o.id === id)?.primType === 'container'), shortcut: 'Ctrl+Maj+G' },
            'sep',
            { label: t('vertex_join', { defaultValue: 'Joindre' }), onClick: joinSelected, disabled: selectedIds.length < 2, shortcut: 'Ctrl+J' },
            { label: `${t('vertex_bool_union',      { defaultValue: 'Union' })} (CSG)`,        onClick: () => void booleanSelected('union'),      disabled: selectedIds.length < 2 },
            { label: `${t('vertex_bool_difference', { defaultValue: 'Différence' })} (CSG)`,   onClick: () => void booleanSelected('difference'), disabled: selectedIds.length < 2 },
            { label: `${t('vertex_bool_intersect',  { defaultValue: 'Intersection' })} (CSG)`, onClick: () => void booleanSelected('intersect'),  disabled: selectedIds.length < 2 },
            'sep',
            { label: `${t('vertex_mirror', { defaultValue: 'Miroir' })} X`, onClick: () => mirrorSelected(0), disabled: !selectedIds.length },
            { label: `${t('vertex_mirror', { defaultValue: 'Miroir' })} Y`, onClick: () => mirrorSelected(1), disabled: !selectedIds.length },
            { label: `${t('vertex_mirror', { defaultValue: 'Miroir' })} Z`, onClick: () => mirrorSelected(2), disabled: !selectedIds.length },
            { label: t('vertex_snap_ground', { defaultValue: 'Poser au sol' }), onClick: snapSelectedToGround, disabled: !selectedIds.length },
            'sep',
            { label: t('vertex_apply_transform', { defaultValue: 'Appliquer la transformation' }), onClick: applyTransforms, disabled: !selectedIds.length },
            { label: t('vertex_reset_transform', { defaultValue: 'Réinitialiser la transformation' }), onClick: resetTransforms, disabled: !selectedIds.length },
            'sep',
            { label: t('vertex_shade_smooth',    { defaultValue: 'Ombrage lisse' }), onClick: () => updateSelected({ shadeFlat: false }), disabled: !selectedIds.length },
            { label: t('vertex_shade_flat_full', { defaultValue: 'Ombrage plat' }),  onClick: () => updateSelected({ shadeFlat: true }),  disabled: !selectedIds.length },
            'sep',
            { label: t('apex_delete_element'), onClick: () => deleteObjects(), disabled: !selectedIds.length, shortcut: 'Suppr' },
          ],
        }, {
          label: t('vertex_menu_sculpt', { defaultValue: 'Sculpture' }),
          items: [
            { label: `${dyntopo.enabled ? '✓ ' : ''}${t('vertex_dyntopo', { defaultValue: 'Topologie dynamique (dyntopo)' })}`, shortcut: 'D',
              onClick: () => setDyntopo(v => ({ ...v, enabled: !v.enabled })) },
            { label: t('vertex_dyntopo_flood', { defaultValue: 'Détail uniforme (tout le maillage)' }),
              onClick: () => floodDetail(), disabled: !selectedIds.length },
            'sep',
            { label: `${symAxes.x ? '✓ ' : ''}${t('vertex_symmetry')} X`, shortcut: 'M', onClick: () => setSymAxes(v => ({ ...v, x: !v.x })) },
            { label: `${symAxes.y ? '✓ ' : ''}${t('vertex_symmetry')} Y`, onClick: () => setSymAxes(v => ({ ...v, y: !v.y })) },
            { label: `${symAxes.z ? '✓ ' : ''}${t('vertex_symmetry')} Z`, onClick: () => setSymAxes(v => ({ ...v, z: !v.z })) },
            'sep',
            { label: t('vertex_brush_new', { defaultValue: 'Nouveau pinceau à partir de l’actif' }),
              onClick: () => void createBrush(activeBrushId) },
            { label: t('vertex_brush_reset', { defaultValue: 'Réinitialiser les réglages' }),
              onClick: () => resetBrush(activeBrushId) },
          ],
        }, {
          label: t('vertex_menu_mesh', { defaultValue: 'Maillage' }),
          items: [
            { label: t('vertex_subdivide', { defaultValue: 'Subdiviser' }),        onClick: () => remeshSelected('subdivide'), disabled: !selectedIds.length },
            { label: t('vertex_decimate',  { defaultValue: 'Décimer' }),           onClick: () => remeshSelected('decimate'),  disabled: !selectedIds.length },
            { label: t('vertex_weld',      { defaultValue: 'Souder les sommets' }), onClick: () => remeshSelected('weld'),     disabled: !selectedIds.length },
            { label: t('vertex_flip_normals', { defaultValue: 'Inverser les normales' }), onClick: () => remeshSelected('flip'), disabled: !selectedIds.length },
            'sep',
            { label: t('vertex_import', { defaultValue: 'Importer un maillage…' }), onClick: () => fileInputRef.current?.click() },
            'sep',
            { label: t('vertex_export_obj',  { defaultValue: 'Exporter en OBJ' }),  onClick: () => exportMesh('obj') },
            { label: t('vertex_export_stl',  { defaultValue: 'Exporter en STL' }),  onClick: () => exportMesh('stl') },
            { label: t('vertex_export_gltf', { defaultValue: 'Exporter en glTF' }), onClick: () => exportMesh('gltf') },
          ],
        }],
        viewExtra: [
          { label: t('vertex_view_front', { defaultValue: 'Vue de face' }),   shortcut: 'Pav. 1', onClick: () => setViewSignal(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'front' })) },
          { label: t('vertex_view_right', { defaultValue: 'Vue de droite' }), shortcut: 'Pav. 3', onClick: () => setViewSignal(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'right' })) },
          { label: t('vertex_view_top',   { defaultValue: 'Vue de dessus' }), shortcut: 'Pav. 7', onClick: () => setViewSignal(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'top' })) },
          { label: t('vertex_view_iso',   { defaultValue: 'Vue isométrique' }), shortcut: 'Pav. 5', onClick: () => setViewSignal(s => ({ seq: (s?.seq ?? 0) + 1, kind: 'iso' })) },
          { label: t('vertex_focus', { defaultValue: 'Cadrer la sélection' }), shortcut: 'F', onClick: () => setFocusSignal(s => s + 1), disabled: !selectedObj },
          'sep',
          { label: `${showGrid ? '✓ ' : ''}${t('vertex_toggle_grid', { defaultValue: 'Grille' })}`,          onClick: () => setShowGrid(v => !v) },
          { label: `${showShadows ? '✓ ' : ''}${t('vertex_toggle_shadows', { defaultValue: 'Ombres' })}`,     onClick: () => setShowShadows(v => !v) },
          { label: `${wireframe ? '✓ ' : ''}${t('vertex_wireframe')}`, shortcut: 'Z',                        onClick: () => setWireframe(v => !v) },
          { label: `${showStats ? '✓ ' : ''}${t('vertex_toggle_stats', { defaultValue: 'Statistiques' })}`,   onClick: () => setShowStats(v => !v) },
        ],
      })}
      topbarActions={<>
        <span className="text-xs px-2 py-0.5 rounded"
              style={{ background: mode !== 'object' ? `${C.accent}22` : C.panel, color: mode !== 'object' ? C.accent : C.textDim }}>
          {t(MODE_LIST.find(m => m.id === mode)?.labelKey ?? 'vertex_mode_object')}
        </span>
        <button onClick={() => saveMut.mutate({ objects })} disabled={saveMut.isPending}
                className="px-3 py-1 text-xs rounded text-white disabled:opacity-50" style={{ background: C.accent }}>
          {saveMut.isPending ? t('vertex_saving') : t('common_save')}
        </button>
      </>}
      optionsBar={<>
        {/* Undo / redo */}
        <button onClick={undo} disabled={!canUndo} title={`${t('menu_undo')} (Ctrl+Z)`}
                className="w-7 h-7 flex items-center justify-center rounded disabled:opacity-30"
                style={{ color: C.textDim }}><Undo2 size={14} /></button>
        <button onClick={redo} disabled={!canRedo} title={`${t('menu_redo')} (Ctrl+Shift+Z)`}
                className="w-7 h-7 flex items-center justify-center rounded disabled:opacity-30"
                style={{ color: C.textDim }}><Redo2 size={14} /></button>
        <div className="w-px h-5 mx-1" style={{ background: C.border }} />
        <ModeDropdown mode={mode} onMode={setMode} />
        <div className="w-px h-5 mx-1" style={{ background: C.border }} />
        <AddObjectButton onAdd={addObject} onImport={() => fileInputRef.current?.click()} />
        <div className="w-px h-5 mx-1" style={{ background: C.border }} />
        {/* Gizmo snapping + transform space (Object Mode) */}
        <button onClick={() => setSnapping(v => !v)} title={t('vertex_snapping', { defaultValue: 'Aimanter (grille / 15° / 0,1)' })}
                className="w-7 h-7 flex items-center justify-center rounded"
                style={{ background: snapping ? C.accent + '33' : 'transparent', color: snapping ? C.accent : C.textDim, border: `1px solid ${snapping ? C.accent : C.border}` }}>
          <Magnet size={13} />
        </button>
        <button onClick={() => setTransformSpace(s => s === 'world' ? 'local' : 'world')}
                title={t('vertex_transform_space', { defaultValue: 'Espace de transformation' })}
                className="flex items-center gap-1 px-2 h-7 rounded text-[11px]"
                style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
          {transformSpace === 'world' ? <Globe size={12} /> : <Box size={12} />}
          {transformSpace === 'world' ? t('vertex_space_world', { defaultValue: 'Monde' }) : t('vertex_space_local', { defaultValue: 'Local' })}
        </button>
        {mode === 'edit' && (
          <>
            <div className="w-px h-5 mx-1" style={{ background: C.border }} />
            <div className="flex items-center gap-0.5">
              {([
                { id: 'vertex' as EditElem, Icon: Circle,   label: t('vertex_elem_vertex', { defaultValue: 'Sommets' }), key: '1' },
                { id: 'edge'   as EditElem, Icon: Minus,    label: t('vertex_elem_edge',   { defaultValue: 'Arêtes' }),  key: '2' },
                { id: 'face'   as EditElem, Icon: Triangle, label: t('vertex_elem_face',   { defaultValue: 'Faces' }),   key: '3' },
              ]).map(({ id, Icon, label, key }) => (
                <button key={id} onClick={() => setEditElem(id)} title={`${label} (${key})`}
                        className="flex items-center gap-1 px-2 h-6 rounded text-[11px]"
                        style={{ background: editElem === id ? C.accent + '33' : 'transparent', color: editElem === id ? C.accent : C.textDim, border: `1px solid ${editElem === id ? C.accent : C.border}` }}>
                  <Icon size={12} /> {label}
                </button>
              ))}
            </div>
          </>
        )}
        <div className="flex-1" />
        {/* Sculpt quick controls: active brush sliders + dyntopo + symmetry axes */}
        {mode === 'sculpt' && (
          <div className="flex items-center gap-2 mr-1">
            <label className="flex items-center gap-1 text-[11px]" style={{ color: C.textDim }}>
              {t('vertex_radius')}
              <RangeSlider min={0.05} max={3} step={0.01} value={activeBrush.settings.radius}
                     onChange={v => patchBrush(activeBrushId, { radius: v })} style={{ width: 70 }} accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_radius')} />
            </label>
            <label className="flex items-center gap-1 text-[11px]" style={{ color: C.textDim }}>
              {t('vertex_strength')}
              <RangeSlider min={0.02} max={1} step={0.01} value={activeBrush.settings.strength}
                     onChange={v => patchBrush(activeBrushId, { strength: v })} style={{ width: 70 }} accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_strength')} />
            </label>
            <button onClick={() => setDyntopo(v => ({ ...v, enabled: !v.enabled }))} title={`Dyntopo (D)`}
                    className="flex items-center gap-1 px-2 h-6 rounded text-[11px]"
                    style={{ background: dyntopo.enabled ? C.accent + '33' : 'transparent', color: dyntopo.enabled ? C.accent : C.textDim, border: `1px solid ${dyntopo.enabled ? C.accent : C.border}` }}>
              <Network size={12} /> Dyntopo
            </button>
            <div className="flex items-center gap-0.5">
              {(['x', 'y', 'z'] as const).map(ax => (
                <button key={ax} onClick={() => setSymAxes(v => ({ ...v, [ax]: !v[ax] }))}
                        title={`${t('vertex_symmetry')} ${ax.toUpperCase()}${ax === 'x' ? ' (M)' : ''}`}
                        className="w-6 h-6 rounded text-[10px] font-medium uppercase"
                        style={{ background: symAxes[ax] ? C.accent + '33' : 'transparent', color: symAxes[ax] ? C.accent : C.textDim, border: `1px solid ${symAxes[ax] ? C.accent : C.border}` }}>
                  {ax}
                </button>
              ))}
            </div>
            <div className="w-px h-5" style={{ background: C.border }} />
          </div>
        )}
        {/* Paint-mode brush settings */}
        {PAINT_MODES.includes(mode) && mode !== 'sculpt' && mode !== 'edit' && (
          <div className="flex items-center gap-2 mr-1">
            {(mode === 'vertex_paint' || mode === 'texture_paint') && (
              <ColorField t={t} C={C} color={paintColor} onChange={setPaintColor} width={26} height={20} />
            )}
            {mode === 'weight_paint' && (
              <label className="flex items-center gap-1 text-[11px]" style={{ color: C.textDim }}>
                {t('vertex_paint_weight')}
                <RangeSlider min={0} max={1} step={0.01} value={paintWeight}
                       onChange={setPaintWeight} style={{ width: 70 }} accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_paint_weight')} />
              </label>
            )}
            <label className="flex items-center gap-1 text-[11px]" style={{ color: C.textDim }}>
              {t('vertex_radius')}
              <RangeSlider min={0.08} max={2} step={0.01} value={brushRadius}
                     onChange={setBrushRadius} style={{ width: 70 }} accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_radius')} />
            </label>
            <label className="flex items-center gap-1 text-[11px]" style={{ color: C.textDim }}>
              {t('vertex_strength')}
              <RangeSlider min={0.02} max={1} step={0.01} value={brushStrength}
                     onChange={setBrushStrength} style={{ width: 70 }} accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_strength')} />
            </label>
            <div className="w-px h-5" style={{ background: C.border }} />
          </div>
        )}
        <button onClick={() => fileInputRef.current?.click()} title={t('vertex_import', { defaultValue: 'Importer un maillage…' })}
                className="flex items-center gap-1 px-2 h-6 rounded text-[11px]"
                style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
          <Upload size={12} /> {t('vertex_import_short', { defaultValue: 'Importer' })}
        </button>
        <button onClick={() => exportMesh('obj')} title={t('vertex_export_obj', { defaultValue: 'Exporter en OBJ' })}
                className="flex items-center gap-1 px-2 h-6 rounded text-[11px]"
                style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
          <Download size={12} /> {t('vertex_export_short', { defaultValue: 'Exporter' })}
        </button>
        <button onClick={() => setFocusSignal(s => s + 1)} disabled={!selectedObj} title={`${t('vertex_focus', { defaultValue: 'Cadrer la sélection' })} (F)`}
                className="flex items-center gap-1 px-2 h-6 rounded text-[11px] disabled:opacity-30"
                style={{ color: C.textDim, border: `1px solid ${C.border}` }}>
          <Crosshair size={12} />
        </button>
        <button onClick={() => setWireframe(v => !v)} title={`${t('vertex_wireframe')} (Z)`}
                className="flex items-center gap-1 px-2 h-6 rounded text-[11px]"
                style={{ background: wireframe ? C.accent + '33' : 'transparent', color: wireframe ? C.accent : C.textDim, border: `1px solid ${wireframe ? C.accent : C.border}` }}>
          <Grid3x3 size={12} /> {t('vertex_wireframe')}
        </button>
      </>}
      toolRail={<ToolbarLeft mode={mode} transformMode={transformMode} onMode={setMode} onTransform={setTransformMode} />}>
      <DockArea theme={C} storageKey="kubuno:paintsharp:vertexDockLayout" viewportBg={C.bg}
        defaultArrangement={{ right: [['outliner'],['properties'],['brush']] }}
        controllerRef={dockCtrl}
        panels={vertexPanels}>
        <div className="w-full h-full" onContextMenu={onViewportBackgroundMenu}>
          <Canvas
            shadows
            camera={{ position: [4, 4, 6], fov: 50 }}
            onCreated={({ gl }) => { gl.setClearColor(new THREE.Color(C.bg)) }}
            onPointerMissed={(e) => { if (!(e as MouseEvent).shiftKey) selectObject(null) }}
          >
            <Viewport
              objects={objects}
              selectedIds={selectedIds}
              activeId={activeId}
              mode={mode}
              transformMode={transformMode}
              brush={activeBrush}
              brushRadius={brushRadius}
              brushStrength={brushStrength}
              paintColor={paintColor}
              paintWeight={paintWeight}
              cursorRef={cursorRef}
              focusSignal={focusSignal}
              viewSignal={viewSignal}
              snapping={snapping}
              transformSpace={transformSpace}
              dyntopo={dyntopo}
              showGrid={showGrid}
              showShadows={showShadows}
              onSelect={selectObject}
              onBeginEdit={record}
              onCommit={commitTransform}
              onMeshCommit={commitMesh}
              onCursorMove={handleCursorMove}
              onCursorClear={handleCursorClear}
              onObjectContextMenu={onViewportObjectMenu}
              onSculptContextMenu={onSculptContextMenu}
              symAxes={symAxes}
              wireframe={wireframe}
              editElem={editElem}
              editAction={editAction}
            />
          </Canvas>

          {/* HUD info */}
          <div className="absolute top-2 left-2 text-[11px] px-2 py-1 rounded pointer-events-none"
               style={{ background: 'rgba(0,0,0,0.55)', color: C.textDim }}>
            {mode === 'sculpt'
              ? selectedObj
                ? [
                    brushDisplayName(t, brushes.find(b => b.id === activeBrushId) ?? BUILTIN_BRUSHES[0]),
                    `R ${activeBrush.settings.radius.toFixed(2)}`,
                    `F ${Math.round(activeBrush.settings.strength * 100)}%`,
                    dyntopo.enabled ? `Dyntopo ${dyntopo.detail.toFixed(3)}` : null,
                    (symAxes.x || symAxes.y || symAxes.z)
                      ? `Sym ${['x', 'y', 'z'].filter(a => symAxes[a as keyof SymAxes]).join('').toUpperCase()}`
                      : null,
                    selectedObj.name,
                  ].filter(Boolean).join(' · ')
                : t('vertex_hud_sculpt_hint')
              : mode === 'object'
                ? t('vertex_hud_select', { mode: transformMode, name: selectedObj ? ` · ${selectedObj.name}` : '' })
                  + (selectedIds.length > 1 ? ` (+${selectedIds.length - 1})` : '')
                : `${t(MODE_LIST.find(m => m.id === mode)?.labelKey ?? '')}${selectedObj ? ' · ' + selectedObj.name : ` - ${t('vertex_select_object')}`}`}
          </div>

          {showStats && (
            <div className="absolute bottom-2 left-2 text-[11px] px-2 py-1 rounded pointer-events-none font-mono"
                 style={{ background: 'rgba(0,0,0,0.55)', color: C.textDim }}>
              {t('vertex_hud_visible_count', { count: objects.filter(o => o.visible).length })}
              {' · '}{t('vertex_stat_verts', { defaultValue: 'Sommets' })} {sceneStats.v.toLocaleString()}
              {' · '}{t('vertex_stat_tris',  { defaultValue: 'Triangles' })} {sceneStats.f.toLocaleString()}
              {selStats && (
                <span style={{ color: C.accent }}>
                  {'  -  '}{t('vertex_hud_selection', { defaultValue: 'Sélection' })} : {selectedIds.length} obj · {selStats.v.toLocaleString()} v · {selStats.f.toLocaleString()} t
                </span>
              )}
            </div>
          )}
        </div>
      </DockArea>

      {/* Hidden file picker for mesh import */}
      <input ref={fileInputRef} type="file" accept=".obj,.stl,.glb,.gltf" hidden
             onChange={e => { const f = e.target.files?.[0]; if (f) handleImportFile(f); e.target.value = '' }} />

      {ctx.menu}
    </EditorShell>
  )
}
