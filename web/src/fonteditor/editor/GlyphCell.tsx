import { useEffect, useRef } from 'react'
import { type FontData } from '../../api'
import { buildGlyphPath } from '../fontGeometry'
import { C, charLabel } from './constants'

// ── Mini glyph cell (overview grid + glyphs panel) ──────────────────────────────
export function GlyphCell({ font, cp, size, active, showLabel, onOpen, onContextMenu }: {
  font: FontData; cp: number; size: number; active?: boolean; showLabel?: boolean
  onOpen: (cp: number) => void
  onContextMenu?: (e: React.MouseEvent, cp: number) => void
}) {
  const ref = useRef<HTMLCanvasElement>(null)
  const glyph = font.glyphs[String(cp)]
  const drawn = !!glyph && glyph.contours.length > 0

  useEffect(() => {
    const canvas = ref.current
    if (!canvas) return
    const dpr = window.devicePixelRatio || 1
    canvas.width = size * dpr
    canvas.height = size * dpr
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, size, size)
    const upem = font.unitsPerEm || 1000
    if (drawn) {
      const scale = (size * 0.62) / upem
      const adv = glyph.advance ?? upem * 0.5
      const ox = (size - adv * scale) / 2
      const oy = size * 0.74
      const path = buildGlyphPath(glyph.contours, (x, y) => [ox + x * scale, oy - y * scale])
      ctx.fillStyle = C.text
      ctx.fill(path, 'evenodd')
    } else {
      // Template character (greyed placeholder, FontForge-style).
      ctx.fillStyle = 'rgba(142,142,142,0.28)'
      ctx.font = `${Math.round(size * 0.56)}px system-ui, sans-serif`
      ctx.textAlign = 'center'
      ctx.textBaseline = 'alphabetic'
      ctx.fillText(String.fromCodePoint(cp), size / 2, size * 0.72)
    }
  }, [font, cp, size, drawn, glyph])

  return (
    <button
      onClick={() => onOpen(cp)}
      onContextMenu={e => onContextMenu?.(e, cp)}
      title={`U+${cp.toString(16).toUpperCase().padStart(4, '0')}`}
      className="flex flex-col items-center rounded transition-colors"
      style={{
        background: active ? C.accent + '26' : C.panel,
        border: `1px solid ${active ? C.accent : C.border}`,
        padding: 2,
      }}
    >
      <canvas ref={ref} style={{ width: size, height: size, display: 'block' }} />
      {showLabel && (
        <span className="text-[10px] leading-tight" style={{ color: drawn ? C.text : C.textDim }}>
          {charLabel(cp)}
        </span>
      )}
    </button>
  )
}
