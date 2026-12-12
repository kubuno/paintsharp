// Vertex editor: mesh export / import.
import * as THREE from 'three'
import { mergeVertices } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { DEFAULT_OBJECT_COLOR } from './model'
import { SceneObject, buildGeometry } from './helpers'

// ── Mesh export / import ──────────────────────────────────────────────────────
// Builds a transient THREE.Group from the visible scene objects for exporting.
export function buildExportGroup(objects: SceneObject[]): THREE.Group {
  const group = new THREE.Group()
  for (const o of objects.filter(x => x.visible)) {
    const geo = buildGeometry(o)
    if (o.mesh?.positions && o.mesh.positions.length === geo.attributes.position.count * 3) {
      (geo.attributes.position.array as Float32Array).set(o.mesh.positions)
      geo.attributes.position.needsUpdate = true
      geo.computeVertexNormals()
    }
    const mat = new THREE.MeshStandardMaterial({
      color: new THREE.Color(o.color ?? DEFAULT_OBJECT_COLOR),
      roughness: o.roughness ?? 0.45, metalness: o.metalness ?? 0.15,
      transparent: (o.opacity ?? 1) < 1, opacity: o.opacity ?? 1,
    })
    const m = new THREE.Mesh(geo, mat)
    m.position.set(...o.position)
    if (o.rotation) m.rotation.set(...o.rotation)
    if (o.scale)    m.scale.set(...o.scale)
    m.name = o.name
    group.add(m)
  }
  return group
}

// Loads an imported file into one or more SceneObjects (primType 'custom').
export async function importMeshFile(file: File): Promise<SceneObject[]> {
  const ext = file.name.split('.').pop()?.toLowerCase() ?? ''
  const base = file.name.replace(/\.[^.]+$/, '')

  const toObject = (geo: THREE.BufferGeometry, name: string, i: number): SceneObject => {
    geo = geo.index ? geo.toNonIndexed().clone() : geo
    // Re-index to share vertices so sculpting stays watertight.
    let g = mergeVertices(geo)
    g.computeBoundingBox()
    const bb = g.boundingBox!
    const c = new THREE.Vector3(); bb.getCenter(c)
    const size = new THREE.Vector3(); bb.getSize(size)
    const maxd = Math.max(size.x, size.y, size.z) || 1
    const s = 1.6 / maxd
    g.translate(-c.x, -c.y, -c.z)
    g.scale(s, s, s)
    g.computeVertexNormals()
    const pos = g.attributes.position as THREE.BufferAttribute
    const uv  = g.getAttribute('uv') as THREE.BufferAttribute | undefined
    const idx = g.getIndex()
    return {
      id: `obj-${Date.now()}-${i}`,
      name,
      primType: 'custom',
      visible: true,
      position: [0, (size.y * s) / 2, 0],
      mesh: {
        positions: Array.from(pos.array as ArrayLike<number>),
        index: idx ? Array.from(idx.array as ArrayLike<number>) : undefined,
        uvs: uv ? Array.from(uv.array as ArrayLike<number>) : undefined,
      },
    }
  }

  if (ext === 'obj') {
    const txt = await file.text()
    const mod = await import('three/examples/jsm/loaders/OBJLoader.js')
    const grp = new mod.OBJLoader().parse(txt) as THREE.Group
    const out: SceneObject[] = []
    grp.traverse((n: any) => { if (n.isMesh) out.push(toObject(n.geometry, n.name || base, out.length)) })
    return out
  }
  if (ext === 'stl') {
    const buf = await file.arrayBuffer()
    const mod = await import('three/examples/jsm/loaders/STLLoader.js')
    const geo = new mod.STLLoader().parse(buf) as THREE.BufferGeometry
    return [toObject(geo, base, 0)]
  }
  if (ext === 'glb' || ext === 'gltf') {
    const buf = await file.arrayBuffer()
    const mod = await import('three/examples/jsm/loaders/GLTFLoader.js')
    const loader = new mod.GLTFLoader()
    const gltf: any = await new Promise((resolve, reject) => loader.parse(buf, '', resolve, reject))
    const out: SceneObject[] = []
    gltf.scene.traverse((n: any) => { if (n.isMesh) out.push(toObject(n.geometry, n.name || base, out.length)) })
    return out
  }
  throw new Error(`Unsupported format: ${ext}`)
}
