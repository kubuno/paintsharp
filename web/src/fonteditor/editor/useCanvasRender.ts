import type { TFunction } from 'i18next'
import type { RefObject } from 'react'
import { useEffect } from 'react'
import { type FontData, type FontGlyphPoint } from '../../api'
import { buildGlyphPath, defaultAdvance } from '../fontGeometry'
import { C, Tool, CanvasState, MetricKey } from './constants'

export interface UseCanvasRenderProps {
  cp: number | null
  font: FontData | null
  canvasRef: RefObject<HTMLCanvasElement | null>
  toScreen: (x: number, y: number, c?: CanvasState) => [number, number]
  cs: CanvasState
  showGrid: boolean
  toFont: (sx: number, sy: number, c?: CanvasState) => [number, number]
  t: TFunction<"paintsharp", undefined>
  hotGuide: MetricKey | "advance" | null
  sel: { contours: number[]; points: string[]; }
  showFill: boolean
  tool: Tool
  penPts: FontGlyphPoint[] | null
  penMouse: [number, number] | null
  pencilPts: [number, number][] | null
  shapeDraft: { x0: number; y0: number; x1: number; y1: number; } | null
  marquee: { x0: number; y0: number; x1: number; y1: number; } | null
}

export function useCanvasRender(p: UseCanvasRenderProps) {
  const { cp, font, canvasRef, toScreen, cs, showGrid, toFont, t, hotGuide, sel, showFill, tool, penPts, penMouse, pencilPts, shapeDraft, marquee } = p
useEffect(() => {
    if (cp == null || !font) return
    const canvas = canvasRef.current
    if (!canvas) return
    const draw = () => {
      const cw = canvas.clientWidth, ch = canvas.clientHeight
      if (!cw || !ch) return
      const dpr = window.devicePixelRatio || 1
      if (canvas.width !== cw * dpr || canvas.height !== ch * dpr) {
        canvas.width = cw * dpr
        canvas.height = ch * dpr
      }
      const ctx = canvas.getContext('2d')
      if (!ctx) return
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.fillStyle = C.bg
      ctx.fillRect(0, 0, cw, ch)

      const g = font.glyphs[String(cp)]
      const adv = g?.advance ?? defaultAdvance(font, cp)

      // Em band (subtle) between origin and advance.
      const [bx0, by0] = toScreen(0, font.ascender, cs)
      const [bx1, by1] = toScreen(adv, font.descender, cs)
      ctx.fillStyle = 'rgba(255,255,255,0.035)'
      ctx.fillRect(bx0, by0, bx1 - bx0, by1 - by0)

      // Unit grid.
      if (showGrid && cs.zoom > 0.12) {
        const step = 100 * cs.zoom >= 24 ? 50 : 100
        ctx.strokeStyle = 'rgba(255,255,255,0.05)'
        ctx.lineWidth = 1
        const [fx0, fy1] = toFont(0, ch, cs)
        const [fx1, fy0] = toFont(cw, 0, cs)
        for (let x = Math.floor(fx0 / step) * step; x <= fx1; x += step) {
          const [sx] = toScreen(x, 0, cs)
          ctx.beginPath(); ctx.moveTo(sx, 0); ctx.lineTo(sx, ch); ctx.stroke()
        }
        for (let y = Math.floor(fy1 / step) * step; y <= fy0; y += step) {
          const [, sy] = toScreen(0, y, cs)
          ctx.beginPath(); ctx.moveTo(0, sy); ctx.lineTo(cw, sy); ctx.stroke()
        }
      }

      // Vertical metrics - every named guide is draggable, so the hovered/dragged
      // one is highlighted and gets a grab knob on the right edge.
      const metricLines: [MetricKey | null, number, string, string][] = [
        ['ascender',  font.ascender,  t('font_ascender'),  'rgba(90,155,220,0.55)'],
        ['capHeight', font.capHeight, t('font_capheight'), 'rgba(142,142,142,0.55)'],
        ['xHeight',   font.xHeight,   t('font_xheight'),   'rgba(142,142,142,0.55)'],
        [null,        0,              t('font_baseline'),  'rgba(214,214,214,0.8)'],
        ['descender', font.descender, t('font_descender'), 'rgba(90,155,220,0.55)'],
      ]
      ctx.font = '10px system-ui, sans-serif'
      ctx.textBaseline = 'bottom'
      for (const [key, y, label, color] of metricLines) {
        const hot = key != null && hotGuide === key
        const [, sy] = toScreen(0, y, cs)
        ctx.strokeStyle = hot ? C.accent : color
        ctx.lineWidth = hot ? 1.5 : 1
        ctx.beginPath(); ctx.moveTo(0, sy); ctx.lineTo(cw, sy); ctx.stroke()
        ctx.fillStyle = hot ? C.accent : 'rgba(142,142,142,0.8)'
        ctx.fillText(key ? `${label} ${Math.round(y)}` : label, 6, sy - 2)
        if (hot) { ctx.fillRect(cw - 12, sy - 3, 8, 6) }
      }

      // Origin + advance lines (the advance one is draggable too).
      const advW = hotGuide === 'advance' ? 2.5 : 1.5
      for (const [x, color, w] of [[0, 'rgba(214,214,214,0.5)', 1], [adv, C.accent, advW]] as [number, string, number][]) {
        const [sx] = toScreen(x, 0, cs)
        ctx.strokeStyle = color
        ctx.lineWidth = w
        ctx.beginPath(); ctx.moveTo(sx, 0); ctx.lineTo(sx, ch); ctx.stroke()
      }
      ctx.fillStyle = C.accent
      const [advSx] = toScreen(adv, 0, cs)
      ctx.fillText(String(Math.round(adv)), advSx + 4, 14)

      // Glyph contours.
      if (g) {
        const selCts = new Set(sel.contours)
        for (const key of sel.points) selCts.add(+key.split(':')[0])
        if (showFill && g.contours.length) {
          const path = buildGlyphPath(g.contours, (x, y) => toScreen(x, y, cs))
          ctx.fillStyle = tool === 'select'
            ? 'rgba(214,214,214,0.82)'
            : 'rgba(214,214,214,0.25)'
          ctx.fill(path, 'evenodd')
        }
        g.contours.forEach((c, ci) => {
          const path = buildGlyphPath([c], (x, y) => toScreen(x, y, cs))
          ctx.strokeStyle = selCts.has(ci) ? C.accent : (showFill && tool === 'select' ? 'rgba(0,0,0,0.35)' : C.textDim)
          ctx.lineWidth = selCts.has(ci) ? 1.5 : 1
          ctx.stroke(path)
        })

        // Points & handles (node/pen tools, or when a contour is selected).
        const showPts = tool === 'node' || tool === 'pen' || selCts.size > 0
        if (showPts) {
          g.contours.forEach((c, ci) => {
            const inSel = selCts.has(ci)
            c.forEach((p, pi) => {
              const key = `${ci}:${pi}`
              const isSel = sel.points.includes(key)
              const [px, py] = toScreen(p.x, p.y, cs)
              // Handles (selected contour or selected point only, to limit clutter).
              if ((inSel || isSel) && tool === 'node') {
                for (const side of ['hIn', 'hOut'] as const) {
                  const h = p[side]
                  if (!h) continue
                  const [hx, hy] = toScreen(h[0], h[1], cs)
                  ctx.strokeStyle = 'rgba(90,155,220,0.6)'
                  ctx.lineWidth = 1
                  ctx.beginPath(); ctx.moveTo(px, py); ctx.lineTo(hx, hy); ctx.stroke()
                  ctx.fillStyle = '#5a9bdc'
                  ctx.beginPath(); ctx.arc(hx, hy, 3, 0, Math.PI * 2); ctx.fill()
                }
              }
              ctx.fillStyle = isSel ? C.accent : (p.hIn || p.hOut ? '#8e8e8e' : '#c9c9c9')
              ctx.strokeStyle = '#1e1e1e'
              ctx.lineWidth = 1
              if (p.hIn || p.hOut) { ctx.beginPath(); ctx.arc(px, py, 3.5, 0, Math.PI * 2); ctx.fill(); ctx.stroke() }
              else { ctx.fillRect(px - 3, py - 3, 6, 6); ctx.strokeRect(px - 3, py - 3, 6, 6) }
            })
          })
        }
      }

      // Pen-in-progress preview.
      if (penPts?.length) {
        ctx.strokeStyle = C.accent
        ctx.lineWidth = 1.2
        const path = new Path2D()
        const [p0x, p0y] = toScreen(penPts[0].x, penPts[0].y, cs)
        path.moveTo(p0x, p0y)
        for (let i = 0; i < penPts.length - 1; i++) {
          const a = penPts[i], b = penPts[i + 1]
          const c1 = a.hOut ?? [a.x, a.y], c2 = b.hIn ?? [b.x, b.y]
          const [c1x, c1y] = toScreen(c1[0], c1[1], cs)
          const [c2x, c2y] = toScreen(c2[0], c2[1], cs)
          const [bx, by] = toScreen(b.x, b.y, cs)
          path.bezierCurveTo(c1x, c1y, c2x, c2y, bx, by)
        }
        ctx.stroke(path)
        // Rubber band to the cursor.
        if (penMouse) {
          const last = penPts[penPts.length - 1]
          const c1 = last.hOut ?? [last.x, last.y]
          const [lx, ly] = toScreen(last.x, last.y, cs)
          const [c1x, c1y] = toScreen(c1[0], c1[1], cs)
          const [mx, my] = toScreen(penMouse[0], penMouse[1], cs)
          ctx.setLineDash([4, 3])
          ctx.beginPath(); ctx.moveTo(lx, ly); ctx.quadraticCurveTo(c1x, c1y, mx, my); ctx.stroke()
          ctx.setLineDash([])
        }
        // Points + closing target on the first one.
        penPts.forEach((p, i) => {
          const [px, py] = toScreen(p.x, p.y, cs)
          if (p.hOut) {
            const [hx, hy] = toScreen(p.hOut[0], p.hOut[1], cs)
            ctx.strokeStyle = 'rgba(90,155,220,0.6)'
            ctx.beginPath(); ctx.moveTo(px, py); ctx.lineTo(hx, hy); ctx.stroke()
            ctx.fillStyle = '#5a9bdc'
            ctx.beginPath(); ctx.arc(hx, hy, 2.6, 0, Math.PI * 2); ctx.fill()
          }
          ctx.fillStyle = C.accent
          ctx.fillRect(px - 3, py - 3, 6, 6)
          if (i === 0 && penPts.length >= 2) {
            ctx.strokeStyle = C.accent
            ctx.beginPath(); ctx.arc(px, py, 7, 0, Math.PI * 2); ctx.stroke()
          }
        })
      }

      // Freehand pencil trace preview.
      if (pencilPts && pencilPts.length >= 2) {
        ctx.strokeStyle = C.accent
        ctx.lineWidth = 1.4
        ctx.beginPath()
        const [p0x, p0y] = toScreen(pencilPts[0][0], pencilPts[0][1], cs)
        ctx.moveTo(p0x, p0y)
        for (let i = 1; i < pencilPts.length; i++) {
          const [px, py] = toScreen(pencilPts[i][0], pencilPts[i][1], cs)
          ctx.lineTo(px, py)
        }
        ctx.stroke()
      }

      // Shape draft preview.
      if (shapeDraft) {
        const [ax, ay] = toScreen(shapeDraft.x0, shapeDraft.y0, cs)
        const [bx2, by2] = toScreen(shapeDraft.x1, shapeDraft.y1, cs)
        ctx.strokeStyle = C.accent
        ctx.lineWidth = 1
        ctx.setLineDash([4, 3])
        if (tool === 'rect') ctx.strokeRect(Math.min(ax, bx2), Math.min(ay, by2), Math.abs(bx2 - ax), Math.abs(by2 - ay))
        else {
          ctx.beginPath()
          ctx.ellipse((ax + bx2) / 2, (ay + by2) / 2, Math.abs(bx2 - ax) / 2, Math.abs(by2 - ay) / 2, 0, 0, Math.PI * 2)
          ctx.stroke()
        }
        ctx.setLineDash([])
      }

      // Marquee.
      if (marquee) {
        const [ax, ay] = toScreen(marquee.x0, marquee.y0, cs)
        const [bx2, by2] = toScreen(marquee.x1, marquee.y1, cs)
        ctx.strokeStyle = C.accent
        ctx.fillStyle = C.accent + '18'
        ctx.lineWidth = 1
        ctx.setLineDash([4, 3])
        const rx = Math.min(ax, bx2), ry = Math.min(ay, by2)
        ctx.fillRect(rx, ry, Math.abs(bx2 - ax), Math.abs(by2 - ay))
        ctx.strokeRect(rx, ry, Math.abs(bx2 - ax), Math.abs(by2 - ay))
        ctx.setLineDash([])
      }
    }
    draw()
    const ro = new ResizeObserver(draw)
    ro.observe(canvas)
    return () => ro.disconnect()
  }, [font, cp, cs, sel, tool, penPts, penMouse, marquee, shapeDraft, pencilPts, showFill, showGrid, hotGuide, toScreen, toFont, t])

  return {  }
}
