import type { EditorState, EditorApi } from './context'

export function makeView(S: EditorState, _F: EditorApi) {
  const { rotRef, setViewState, viewSizeRef, vsRef } = S
 // eslint-disable-line react-hooks/exhaustive-deps

  // ── Screen ↔ Doc coords ───────────────────────────────────────────────────
  // Rotate a screen point about the viewport centre by `ang` radians.
  function rotAround(cx: number, cy: number, ang: number): [number, number] {
    if (!ang) return [cx, cy]
    const { w, h } = viewSizeRef.current
    const cvx = w / 2, cvy = h / 2
    const dx = cx - cvx, dy = cy - cvy
    const cs = Math.cos(ang), sn = Math.sin(ang)
    return [cvx + (dx * cs - dy * sn), cvy + (dx * sn + dy * cs)]
  }


  // Undo the viewport-centre rotation: maps a rotated screen point back to the
  // un-rotated ("base") screen space where pan/zoom are axis-aligned.
  function screenToBase(cx: number, cy: number): [number, number] {
    return rotAround(cx, cy, -rotRef.current)
  }


  function screenToDoc(cx: number, cy: number): [number, number] {
    const vs = vsRef.current
    const [bx, by] = screenToBase(cx, cy)
    return [Math.round((bx - vs.panX) / vs.zoom), Math.round((by - vs.panY) / vs.zoom)]
  }


  // Doc → screen px (forward of screenToDoc; applies pan/zoom then rotation).
  function docToScreen(dx: number, dy: number): [number, number] {
    const vs = vsRef.current, rot = rotRef.current
    const bx = vs.panX + dx * vs.zoom, by = vs.panY + dy * vs.zoom
    if (!rot) return [bx, by]
    const { w, h } = viewSizeRef.current
    const cvx = w / 2, cvy = h / 2
    const ex = bx - cvx, ey = by - cvy
    const cs = Math.cos(rot), sn = Math.sin(rot)
    return [cvx + (ex * cs - ey * sn), cvy + (ex * sn + ey * cs)]
  }


  // Zoom by `factor`, keeping the doc point under (cx,cy) screen px fixed (works
  // under rotation because the maths is done in un-rotated "base" screen space).
  function zoomAtPoint(cx: number, cy: number, factor: number) {
    setViewState(prev => {
      const nz = Math.min(20, Math.max(0.02, prev.zoom * factor))
      const [bx, by] = screenToBase(cx, cy)
      const k = nz / prev.zoom
      return { zoom: nz, panX: bx - (bx - prev.panX) * k, panY: by - (by - prev.panY) * k }
    })
  }

  // Set an absolute zoom while keeping the point under (cx,cy) fixed (scrubby zoom).
  function setZoomAt(cx: number, cy: number, newZoom: number) {
    setViewState(prev => {
      const nz = Math.min(20, Math.max(0.02, newZoom))
      const [bx, by] = screenToBase(cx, cy)
      const k = nz / prev.zoom
      return { zoom: nz, panX: bx - (bx - prev.panX) * k, panY: by - (by - prev.panY) * k }
    })
  }

  return { rotAround, screenToBase, screenToDoc, docToScreen, zoomAtPoint, setZoomAt }
}
