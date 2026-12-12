import type { RefObject } from 'react'
import { useCallback } from 'react'
import { type FontData } from '../../api'
import { buildGlyphPath, closestOnSegment } from '../fontGeometry'
import { CanvasState, MetricKey, METRIC_KEYS } from './constants'

export interface UseHitTestingProps {
  cp: number | null
  fontRef: RefObject<FontData | null>
  toScreen: (x: number, y: number, c?: CanvasState) => [number, number]
  selectedContourIdxs: () => number[]
  canvasRef: RefObject<HTMLCanvasElement | null>
  toFont: (sx: number, sy: number, c?: CanvasState) => [number, number]
  csRef: RefObject<CanvasState>
}

export function useHitTesting(p: UseHitTestingProps) {
  const { cp, fontRef, toScreen, selectedContourIdxs, canvasRef, toFont, csRef } = p
const hitPoint = useCallback((sx: number, sy: number): { ci: number; pi: number } | null => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return null
    for (let ci = 0; ci < g.contours.length; ci++) {
      const c = g.contours[ci]
      for (let pi = 0; pi < c.length; pi++) {
        const [px, py] = toScreen(c[pi].x, c[pi].y)
        if (Math.hypot(px - sx, py - sy) <= 6) return { ci, pi }
      }
    }
    return null
  }, [cp, toScreen])

  const hitHandle = useCallback((sx: number, sy: number): { ci: number; pi: number; side: 'hIn' | 'hOut' } | null => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return null
    // Only handles of points in selected contours / selected points are visible.
    const visible = new Set(selectedContourIdxs())
    for (let ci = 0; ci < g.contours.length; ci++) {
      if (!visible.has(ci)) continue
      const c = g.contours[ci]
      for (let pi = 0; pi < c.length; pi++) {
        for (const side of ['hIn', 'hOut'] as const) {
          const h = c[pi][side]
          if (!h) continue
          const [px, py] = toScreen(h[0], h[1])
          if (Math.hypot(px - sx, py - sy) <= 6) return { ci, pi, side }
        }
      }
    }
    return null
  }, [cp, toScreen, selectedContourIdxs])

  const hitContour = useCallback((sx: number, sy: number): number | null => {
    const canvas = canvasRef.current
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!canvas || !g) return null
    const ctx = canvas.getContext('2d')
    if (!ctx) return null
    ctx.save()
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.lineWidth = 8
    let hit: number | null = null
    for (let ci = g.contours.length - 1; ci >= 0; ci--) {
      const path = buildGlyphPath([g.contours[ci]], (x, y) => toScreen(x, y))
      if (ctx.isPointInStroke(path, sx, sy) || ctx.isPointInPath(path, sx, sy, 'evenodd')) { hit = ci; break }
    }
    ctx.restore()
    return hit
  }, [cp, toScreen])

  /** Horizontal metric guide under the cursor (baseline excluded: it IS the origin). */
  const hitMetric = useCallback((sy: number): MetricKey | null => {
    const f = fontRef.current
    if (!f) return null
    let best: { key: MetricKey; d: number } | null = null
    for (const key of METRIC_KEYS) {
      const [, gy] = toScreen(0, f[key])
      const d = Math.abs(gy - sy)
      if (d <= 5 && (!best || d < best.d)) best = { key, d }
    }
    return best?.key ?? null
  }, [toScreen])

  const hitSegment = useCallback((sx: number, sy: number): { ci: number; pi: number; t: number } | null => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return null
    const [fx, fy] = toFont(sx, sy)
    const tolF = 6 / csRef.current.zoom
    let best: { ci: number; pi: number; t: number; dist: number } | null = null
    for (let ci = 0; ci < g.contours.length; ci++) {
      const c = g.contours[ci]
      for (let pi = 0; pi < c.length; pi++) {
        const r = closestOnSegment(c[pi], c[(pi + 1) % c.length], [fx, fy])
        if (r.dist <= tolF && (!best || r.dist < best.dist)) best = { ci, pi, t: r.t, dist: r.dist }
      }
    }
    return best
  }, [cp, toFont])

  return { hitMetric, hitPoint, hitHandle, hitContour, hitSegment }
}
