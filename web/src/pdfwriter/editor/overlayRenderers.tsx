import type { TFunction } from 'i18next'
import type { RefObject } from 'react'
import { type Annotation } from '../../api'
import { Tool } from './constants'

export interface BuildOverlayRenderersProps {
  activeTool: Tool
  selectedIds: string[]
  scale: number
  annotations: Annotation[]
  bboxOf: (a: Annotation) => { x: number; y: number; w: number; h: number; }
  selectedId: string | null
  rotationOf: (a: Annotation) => number
  coordsFromEvent: (e: React.MouseEvent) => { x: number; y: number; }
  elDragRef: RefObject<{ id: string; mode: "move" | "resize" | "rotate"; handle?: string; startX: number; startY: number; orig: { x: number; y: number; width: number; height: number; }; origRot?: number; center?: { x: number; y: number; }; startAngle?: number; group?: { id: string; x: number; y: number; }[]; moved?: boolean; } | null>
  pxToPoint: (px: number) => number
  t: TFunction<"paintsharp", undefined>
  startResize: (e: React.MouseEvent, a: Annotation, handle: string) => void
  shapeDraft: { x: number; y: number; w: number; h: number; } | null
  selectedColor: string
  guides: { v: number[]; h: number[]; }
  pageH: number
  pageW: number
  marquee: { x: number; y: number; w: number; h: number; } | null
}

export function buildOverlayRenderers(p: BuildOverlayRenderersProps) {
  const { activeTool, selectedIds, scale, annotations, bboxOf, selectedId, rotationOf, coordsFromEvent, elDragRef, pxToPoint, t, startResize, shapeDraft, selectedColor, guides, pageH, pageW, marquee } = p
const renderResizeHandles = () => {
    if (activeTool !== 'select' || !selectedIds.length) return null
    const px = (n: number) => n * scale
    // Multi-selection: light frame around each element (no handles).
    if (selectedIds.length > 1) {
      return (
        <g pointerEvents="none">
          {selectedIds.map(idSel => {
            const el = annotations.find(z => z.id === idSel); if (!el) return null
            const b = bboxOf(el)
            return <rect key={idSel} x={px(b.x) - 1} y={px(b.y) - 1} width={px(b.w) + 2} height={px(b.h) + 2}
              fill="#1a73e814" stroke="#1a73e8" strokeWidth={1} strokeDasharray="3,2" />
          })}
        </g>
      )
    }
    const a = annotations.find(x => x.id === selectedId) as unknown as { x: number; y: number; width?: number; height?: number } | undefined
    if (!a || a.width == null || a.height == null) return null
    const S = 8
    const ann = annotations.find(x => x.id === selectedId)!
    const rot = rotationOf(ann)
    const cx = a.x + a.width / 2, cy = a.y + a.height / 2
    const pts: Array<[string, number, number]> = [
      ['nw', a.x, a.y], ['n', a.x + a.width / 2, a.y], ['ne', a.x + a.width, a.y],
      ['e', a.x + a.width, a.y + a.height / 2], ['se', a.x + a.width, a.y + a.height],
      ['s', a.x + a.width / 2, a.y + a.height], ['sw', a.x, a.y + a.height], ['w', a.x, a.y + a.height / 2],
    ]
    // Rotation handle: above the top edge, linked by a short line.
    const rotY = a.y - 22 / scale
    const startRotate = (e: React.MouseEvent) => {
      e.stopPropagation()
      const { x: mx, y: my } = coordsFromEvent(e)
      const c = { x: cx, y: cy }
      elDragRef.current = {
        id: ann.id, mode: 'rotate', startX: mx, startY: my,
        orig: { x: a.x, y: a.y, width: a.width!, height: a.height! },
        origRot: rot, center: c,
        startAngle: Math.atan2(pxToPoint(my) - c.y, pxToPoint(mx) - c.x),
      }
    }
    return (
      <g transform={rot ? `rotate(${rot} ${px(cx)} ${px(cy)})` : undefined}>
        <rect x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
          fill="none" stroke="#1a73e8" strokeWidth={1} strokeDasharray="4,2" pointerEvents="none" />
        <line x1={px(cx)} y1={px(a.y)} x2={px(cx)} y2={px(rotY)} stroke="#1a73e8" strokeWidth={1} pointerEvents="none" />
        <circle cx={px(cx)} cy={px(rotY)} r={5.5}
          fill="#fff" stroke="#1a73e8" strokeWidth={1.5}
          style={{ cursor: 'grab' }}
          onMouseDown={startRotate}>
          <title>{t('pdf_rotate_handle', { defaultValue: 'Pivoter (Maj = par 15°)' })}</title>
        </circle>
        {pts.map(([h, hx, hy]) => (
          <rect key={h} x={px(hx) - S / 2} y={px(hy) - S / 2} width={S} height={S}
            fill="#fff" stroke="#1a73e8" strokeWidth={1.5}
            style={{ cursor: `${h}-resize` }}
            onMouseDown={(e) => startResize(e, ann, h)} />
        ))}
      </g>
    )
  }

  // ── Draft while drawing a shape ──────────────────────────────────────
  const renderShapeDraft = () => {
    if (!shapeDraft) return null
    const { x, y, w, h } = shapeDraft
    const px = (n: number) => n * scale
    if (['highlight', 'underline', 'strikethrough'].includes(activeTool)) {
      return (
        <rect
          x={px(x)} y={px(y)} width={px(w)} height={px(h)}
          fill={selectedColor} fillOpacity={0.3}
          stroke={selectedColor} strokeWidth={1} strokeDasharray="3,2"
          pointerEvents="none"
        />
      )
    }
    if (activeTool === 'rect') {
      return (
        <rect
          x={px(x)} y={px(y)} width={px(w)} height={px(h)}
          fill="none" stroke={selectedColor} strokeWidth={2} strokeDasharray="4,2"
          pointerEvents="none"
        />
      )
    }
    if (activeTool === 'ellipse') {
      return (
        <ellipse
          cx={px(x + w / 2)} cy={px(y + h / 2)}
          rx={px(w / 2)} ry={px(h / 2)}
          fill="none" stroke={selectedColor} strokeWidth={2} strokeDasharray="4,2"
          pointerEvents="none"
        />
      )
    }
    if (activeTool === 'line' || activeTool === 'arrow') {
      return (
        <line
          x1={px(x)} y1={px(y)} x2={px(x + w)} y2={px(y + h)}
          stroke={selectedColor} strokeWidth={2} strokeDasharray="4,2"
          pointerEvents="none"
        />
      )
    }
    return null
  }

  // ── Magnetic alignment guides (while dragging) ──────────────
  const renderGuides = () => {
    if (!guides.v.length && !guides.h.length) return null
    const px = (n: number) => n * scale
    return (
      <g pointerEvents="none">
        {guides.v.map((gx, i) => <line key={`v${i}`} x1={px(gx)} y1={0} x2={px(gx)} y2={px(pageH)} stroke="#e0457b" strokeWidth={1} strokeDasharray="4,3" />)}
        {guides.h.map((gy, i) => <line key={`h${i}`} x1={0} y1={px(gy)} x2={px(pageW)} y2={px(gy)} stroke="#e0457b" strokeWidth={1} strokeDasharray="4,3" />)}
      </g>
    )
  }

  // ── Rubber-band selection rectangle ───────────────────────────────────────
  const renderMarquee = () => {
    if (!marquee) return null
    return <rect x={marquee.x} y={marquee.y} width={marquee.w} height={marquee.h}
      fill="#1a73e81f" stroke="#1a73e8" strokeWidth={1} strokeDasharray="4,2" pointerEvents="none" />
  }

  return { renderResizeHandles, renderShapeDraft, renderGuides, renderMarquee }
}
