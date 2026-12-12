import type { TFunction } from 'i18next'
import { type Annotation } from '../../api'
import { svgPathBounds } from '../pdfExport'
import { Tool, STAMP_TYPES } from './constants'

export interface BuildAnnotationRenderersProps {
  selectedIds: string[]
  annotations: Annotation[]
  rotationOf: (a: Annotation) => number
  bboxOf: (a: Annotation) => { x: number; y: number; w: number; h: number; }
  scale: number
  activeTool: Tool
  toggleSel: (id: string) => void
  t: TFunction<"paintsharp", undefined>
}

export function buildAnnotationRenderers(p: BuildAnnotationRenderersProps) {
  const { selectedIds, annotations, rotationOf, bboxOf, scale, activeTool, toggleSel, t } = p
const selectedSet = new Set(selectedIds)
  // Each rotated annotation is wrapped in a <g rotate> around the centre
  // of its bounding box (the body is rendered in the unrotated frame).
  const renderAnnotations = () => annotations.map(ann => {
    const body = renderAnnBody(ann)
    if (!body) return null
    const rot = rotationOf(ann)
    if (!rot) return body
    const b = bboxOf(ann)
    return (
      <g key={`rot-${ann.id}`} transform={`rotate(${rot} ${(b.x + b.w / 2) * scale} ${(b.y + b.h / 2) * scale})`}>
        {body}
      </g>
    )
  })

  const renderAnnBody = (ann: Annotation) => {
    const isSelected = selectedSet.has(ann.id)
    const sel = isSelected ? 'drop-shadow(0 0 3px #1a73e8)' : undefined

    // The overlay mousedown already handles selection + move; the click is kept
    // here only for the Shift-click add/remove without moving.
    const onSelect = (e: React.MouseEvent) => {
      if (activeTool === 'select' && e.shiftKey) { e.stopPropagation(); toggleSel(ann.id) }
    }

    const px = (n: number) => n * scale

    switch (ann.type) {
      case 'highlight':
      case 'underline':
      case 'strikethrough': {
        const a = ann as import('../../api').MarkupAnnotation
        return (
          <rect
            key={ann.id}
            x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
            fill={a.type === 'highlight' ? a.color : 'none'}
            fillOpacity={a.type === 'highlight' ? a.opacity : 0}
            stroke={a.type !== 'highlight' ? a.color : 'none'}
            strokeWidth={a.type === 'underline' ? 1.5 : a.type === 'strikethrough' ? 1.5 : 0}
            style={{ filter: sel, cursor: 'pointer' }}
            onClick={onSelect}
          />
        )
      }

      case 'text': {
        const a = ann as import('../../api').TextAnnotation
        if (a.invisible) {
          // Invisible OCR layer: selectable (dashed frame when hovering
          // the selection) but transparent - the scan stays visible underneath.
          return (
            <rect
              key={ann.id}
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              fill="transparent"
              stroke={isSelected ? '#1a73e8' : 'none'} strokeWidth={1} strokeDasharray="3,2"
              style={{ cursor: 'pointer' }}
              onClick={onSelect}
            />
          )
        }
        return (
          <g key={ann.id} style={{ cursor: 'pointer' }} onClick={onSelect}>
            {/* The selection frame + handles are rendered by renderResizeHandles (avoids duplicates).
                Pas de filtre drop-shadow ici → pas de halo bleu derrière le texte. */}
            {a.scaleX != null ? (
              // EXTRACTED text: rendered as SVG <text> (much lighter than foreignObject -
              // crucial on dense pages); stretched horizontally via a matrix
              // to match the original width, anchored left on px(a.x).
              <text
                x={px(a.x)} y={px(a.y + a.fontSize)}
                fontSize={a.fontSize * scale}
                fontFamily={a.fontFamily}
                fill={a.color}
                fontWeight={a.bold ? 'bold' : 'normal'}
                fontStyle={a.italic ? 'italic' : 'normal'}
                transform={a.scaleX !== 1 ? `matrix(${a.scaleX},0,0,1,${px(a.x) * (1 - a.scaleX)},0)` : undefined}
                style={{ whiteSpace: 'pre', cursor: activeTool === 'select' ? 'move' : 'pointer' }}
              >
                {a.content}
              </text>
            ) : (
              <foreignObject x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}>
                <div
                  style={{
                    fontSize:   a.fontSize * scale,
                    fontFamily: a.fontFamily,
                    color:      a.color,
                    fontWeight: a.bold ? 'bold' : 'normal',
                    fontStyle:  a.italic ? 'italic' : 'normal',
                    textDecoration: a.underline ? 'underline' : undefined,
                    textAlign:  a.align,
                    lineHeight: 1.2,
                    width:      '100%',
                    height:     '100%',
                    overflow:   'hidden',
                    background: a.backgroundColor || 'transparent',
                    border:     a.borderColor ? `1px solid ${a.borderColor}` : 'none',
                    padding:    '2px',
                    whiteSpace: 'pre-wrap',
                    wordBreak:  'break-word',
                  }}
                >
                  {a.content}
                </div>
              </foreignObject>
            )}
          </g>
        )
      }

      case 'sticky-note': {
        const a = ann as import('../../api').StickyNoteAnnotation
        return (
          <g key={ann.id} style={{ filter: sel, cursor: 'pointer' }} onClick={onSelect}>
            <rect
              x={px(a.x)} y={px(a.y)} width={20} height={20}
              fill={a.color} rx={2}
              stroke={isSelected ? '#1a73e8' : 'rgba(0,0,0,0.2)'} strokeWidth={1}
            />
            {a.isOpen && (
              <foreignObject x={px(a.x) + 22} y={px(a.y)} width={180} height={100}>
                <div style={{
                  background: a.color, border: '1px solid rgba(0,0,0,0.2)',
                  borderRadius: 4, padding: 6, fontSize: 11,
                  whiteSpace: 'pre-wrap', wordBreak: 'break-word',
                  boxShadow: '2px 2px 6px rgba(0,0,0,0.15)',
                }}>
                  {a.content || t('pdf_empty_note')}
                </div>
              </foreignObject>
            )}
          </g>
        )
      }

      case 'freehand': {
        const a = ann as import('../../api').FreehandAnnotation
        if (a.points.length < 2) return null
        const d = a.points.map((p, i) =>
          `${i === 0 ? 'M' : 'L'}${px(p[0])},${px(p[1])}`
        ).join(' ')
        return (
          <path
            key={ann.id}
            d={d}
            fill="none"
            stroke={a.color}
            strokeWidth={a.strokeWidth * scale}
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity={a.opacity}
            style={{ filter: sel, cursor: 'pointer' }}
            onClick={onSelect}
          />
        )
      }

      case 'rect':
      case 'ellipse': {
        const a = ann as import('../../api').ShapeAnnotation
        const dash = a.lineStyle === 'dashed' ? `${Math.max(4, a.strokeWidth * 3) * scale},${Math.max(3, a.strokeWidth * 2) * scale}`
          : a.lineStyle === 'dotted' ? `${Math.max(0.8, a.strokeWidth * 0.8) * scale},${Math.max(2.5, a.strokeWidth * 2) * scale}` : undefined
        if (a.type === 'rect') {
          return (
            <rect
              key={ann.id}
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              fill={a.fillColor || 'none'} fillOpacity={a.fillOpacity || 0}
              stroke={a.strokeColor} strokeWidth={a.strokeWidth * scale}
              strokeDasharray={dash} strokeLinecap="round"
              opacity={a.opacity}
              style={{ filter: sel, cursor: 'pointer' }}
              onClick={onSelect}
            />
          )
        }
        return (
          <ellipse
            key={ann.id}
            cx={px(a.x + a.width / 2)} cy={px(a.y + a.height / 2)}
            rx={px(a.width / 2)} ry={px(a.height / 2)}
            fill={a.fillColor || 'none'} fillOpacity={a.fillOpacity || 0}
            stroke={a.strokeColor} strokeWidth={a.strokeWidth * scale}
            strokeDasharray={dash} strokeLinecap="round"
            opacity={a.opacity}
            style={{ filter: sel, cursor: 'pointer' }}
            onClick={onSelect}
          />
        )
      }

      case 'line':
      case 'arrow': {
        const a = ann as import('../../api').ShapeAnnotation
        const x1 = px(a.x), y1 = px(a.y)
        const x2 = px(a.x + a.width), y2 = px(a.y + a.height)
        const dash = a.lineStyle === 'dashed' ? `${Math.max(4, a.strokeWidth * 3) * scale},${Math.max(3, a.strokeWidth * 2) * scale}`
          : a.lineStyle === 'dotted' ? `${Math.max(0.8, a.strokeWidth * 0.8) * scale},${Math.max(2.5, a.strokeWidth * 2) * scale}` : undefined
        return (
          <g key={ann.id} style={{ filter: sel, cursor: 'pointer' }} onClick={onSelect}>
            {a.type === 'arrow' && (
              <defs>
                <marker id={`arrow-${ann.id}`} markerWidth={10} markerHeight={7} refX={9} refY={3.5} orient="auto" markerUnits="strokeWidth">
                  <polygon points="0 0, 10 3.5, 0 7" fill={a.strokeColor} />
                </marker>
              </defs>
            )}
            {/* Invisible enlarged hit area (thin lines are hard to grab). */}
            <line x1={x1} y1={y1} x2={x2} y2={y2} stroke="transparent" strokeWidth={Math.max(10, a.strokeWidth * scale + 8)} />
            <line
              x1={x1} y1={y1} x2={x2} y2={y2}
              stroke={a.strokeColor} strokeWidth={a.strokeWidth * scale}
              strokeDasharray={dash} strokeLinecap="round"
              opacity={a.opacity}
              markerEnd={a.type === 'arrow' ? `url(#arrow-${ann.id})` : undefined}
            />
          </g>
        )
      }

      case 'stamp': {
        const a = ann as import('../../api').StampAnnotation
        const isCustom = a.stampType === 'custom'
        const s = isCustom
          ? { color: a.color || '#d93025', label: (a.customLabel || 'STAMP').toUpperCase() }
          : (() => { const st = STAMP_TYPES.find(x => x.key === a.stampType); return st ? { color: st.color, label: t(st.labelKey) } : null })()
        if (!s) return null
        const fs = Math.min(20, Math.max(8, a.height * 0.42)) * scale
        return (
          <g key={ann.id} style={{ filter: sel, cursor: 'pointer', opacity: a.opacity }} onClick={onSelect}>
            <rect
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              fill="none" stroke={s.color} strokeWidth={2.5 * scale} rx={3 * scale}
            />
            <text
              x={px(a.x + a.width / 2)} y={px(a.y + a.height / 2)}
              textAnchor="middle" dominantBaseline="central" fill={s.color}
              fontSize={fs} fontWeight="bold" fontFamily="Helvetica, Arial, sans-serif"
              letterSpacing="1"
            >
              {s.label}
            </text>
          </g>
        )
      }

      case 'signature': {
        const a = ann as import('../../api').SignatureAnnotation
        if (!a.signatureData) return null
        const isDataUri = a.signatureData.startsWith('data:')
        if (isDataUri) {
          return (
            <image
              key={ann.id}
              href={a.signatureData}
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              preserveAspectRatio="xMidYMid meet"
              style={{ filter: sel, cursor: 'pointer' }}
              onClick={onSelect}
            />
          )
        }
        // SVG path (signature pad coordinates): scaled to fit
        // inside the placed box, centred, ratio kept - consistent with the export.
        const b = svgPathBounds(a.signatureData)
        const s = b ? Math.min(px(a.width) / b.w, px(a.height) / b.h) : 1
        const tx = b ? px(a.x) - b.x * s + (px(a.width) - b.w * s) / 2 : px(a.x)
        const ty = b ? px(a.y) - b.y * s + (px(a.height) - b.h * s) / 2 : px(a.y)
        return (
          <g
            key={ann.id}
            transform={`translate(${tx}, ${ty}) scale(${s})`}
            style={{ filter: sel, cursor: 'pointer' }}
            onClick={onSelect}
          >
            <path d={a.signatureData} fill="none" stroke={a.color || '#1a1a1a'}
              strokeWidth={s > 0 ? (1.5 * scale) / s : 1.5} strokeLinecap="round" strokeLinejoin="round" />
            {/* Full-box clickable area (the path alone is hard to grab). */}
            <rect x={b ? b.x : 0} y={b ? b.y : 0} width={b ? b.w : 10} height={b ? b.h : 10} fill="transparent" stroke="none" />
          </g>
        )
      }

      case 'form-text': {
        const a = ann as import('../../api').FormFieldAnnotation
        return (
          <g key={ann.id} style={{ filter: sel, cursor: 'pointer' }} onClick={onSelect}>
            <rect
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              fill="white" stroke={isSelected ? '#1a73e8' : '#aaa'} strokeWidth={1} rx={2}
            />
            {a.label && (
              <text x={px(a.x) + 4} y={px(a.y) - 4} fontSize={9} fill="#666">
                {a.label}
              </text>
            )}
            {String(a.value) && (
              <text x={px(a.x) + 4} y={px(a.y) + px(a.height) / 2 + 4} fontSize={12} fill="#333">
                {String(a.value)}
              </text>
            )}
          </g>
        )
      }

      case 'form-checkbox': {
        const a = ann as import('../../api').FormFieldAnnotation
        return (
          <g key={ann.id} style={{ filter: sel, cursor: 'pointer' }} onClick={onSelect}>
            <rect
              x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
              fill="white" stroke={isSelected ? '#1a73e8' : '#aaa'} strokeWidth={1} rx={2}
            />
            {a.value === true && (
              <path
                d={`M${px(a.x) + 3},${px(a.y) + px(a.height) / 2}
                   L${px(a.x) + px(a.width) / 2 - 1},${px(a.y) + px(a.height) - 3}
                   L${px(a.x) + px(a.width) - 2},${px(a.y) + 3}`}
                fill="none" stroke="#1a73e8" strokeWidth={2}
              />
            )}
          </g>
        )
      }

      case 'image': {
        const a = ann as import('../../api').ImageAnnotation
        return (
          <image
            key={ann.id}
            href={a.src}
            x={px(a.x)} y={px(a.y)} width={px(a.width)} height={px(a.height)}
            preserveAspectRatio="none"
            opacity={a.opacity ?? 1}
            style={{ cursor: activeTool === 'select' ? 'move' : 'pointer' }}
            onClick={onSelect}
          />
        )
      }

      default:
        return null
    }
  }

  return { renderAnnotations }
}
