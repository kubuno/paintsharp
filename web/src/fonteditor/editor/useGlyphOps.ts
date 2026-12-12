import type { Dispatch, SetStateAction, RefObject } from 'react'
import { useCallback } from 'react'
import { type FontContour, type FontData, type FontGlyph, type FontGlyphPoint } from '../../api'
import {
  contoursBounds, offsetContours, pathfinderContours, simplifyContour, smoothContour, splitSegment,
  type PathfinderOp,
} from '../fontGeometry'

export interface UseGlyphOpsProps {
  cp: number | null
  commit: (mut: (f: FontData) => void) => void
  setSel: Dispatch<SetStateAction<{ contours: number[]; points: string[]; }>>
  fontRef: RefObject<FontData | null>
  clipboardRef: RefObject<FontContour[] | null>
  ensureGlyph: (f: FontData, code: number) => FontGlyph
  viewRef: RefObject<number | "grid">
  selRef: RefObject<{ contours: number[]; points: string[]; }>
  selectedContourIdxs: () => number[]
  penRef: RefObject<FontGlyphPoint[] | null>
  setPenPts: Dispatch<SetStateAction<FontGlyphPoint[] | null>>
  setPenMouse: Dispatch<SetStateAction<[number, number] | null>>
}

export function useGlyphOps(p: UseGlyphOpsProps) {
  const { cp, commit, setSel, fontRef, clipboardRef, ensureGlyph, viewRef, selRef, selectedContourIdxs, penRef, setPenPts, setPenMouse } = p
const togglePointSmooth = useCallback((ci: number, pi: number) => {
    if (cp == null) return
    commit(f => {
      const g = f.glyphs[String(cp)]
      const pt = g?.contours[ci]?.[pi]
      if (!g || !pt) return
      if (pt.hIn || pt.hOut) { delete pt.hIn; delete pt.hOut }
      else {
        const c = g.contours[ci]
        const prev = c[(pi - 1 + c.length) % c.length]
        const next = c[(pi + 1) % c.length]
        const dx = next.x - prev.x, dy = next.y - prev.y
        const len = Math.hypot(dx, dy) || 1
        const hl = Math.max(20, len / 4)
        pt.hOut = [Math.round(pt.x + (dx / len) * hl), Math.round(pt.y + (dy / len) * hl)]
        pt.hIn  = [Math.round(pt.x - (dx / len) * hl), Math.round(pt.y - (dy / len) * hl)]
      }
    })
  }, [cp, commit])

  const insertPointOnSegment = useCallback((ci: number, pi: number, tt: number) => {
    if (cp == null) return
    commit(f => {
      const c = f.glyphs[String(cp)]?.contours[ci]
      if (!c) return
      const a = c[pi], b = c[(pi + 1) % c.length]
      const r = splitSegment(a, b, tt)
      c[pi] = r.a
      c[(pi + 1) % c.length] = r.b
      c.splice(pi + 1, 0, r.mid)
    })
  }, [cp, commit])

  const deletePointAt = useCallback((ci: number, pi: number) => {
    if (cp == null) return
    commit(f => {
      const g = f.glyphs[String(cp)]
      const c = g?.contours[ci]
      if (!g || !c) return
      if (c.length <= 3) g.contours.splice(ci, 1)
      else c.splice(pi, 1)
    })
    setSel({ contours: [], points: [] })
  }, [cp, commit])

  // ── Glyph-level ops (overview grid / glyphs panel context menu) ───────────────
  const copyGlyphAt = useCallback((code: number) => {
    const g = fontRef.current?.glyphs[String(code)]
    clipboardRef.current = g ? (JSON.parse(JSON.stringify(g.contours)) as FontContour[]) : []
  }, [])

  const pasteIntoGlyphAt = useCallback((code: number) => {
    const clip = clipboardRef.current
    if (!clip?.length) return
    commit(f => { ensureGlyph(f, code).contours.push(...(JSON.parse(JSON.stringify(clip)) as FontContour[])) })
  }, [commit, ensureGlyph])

  const clearGlyphAt = useCallback((code: number) => {
    commit(f => { const g = f.glyphs[String(code)]; if (g) g.contours = [] })
    if (viewRef.current === code) setSel({ contours: [], points: [] })
  }, [commit])

  const deleteSel = useCallback(() => {
    if (cp == null) return
    const s = selRef.current
    if (!s.points.length && !s.contours.length) return
    commit(f => {
      const g = f.glyphs[String(cp)]
      if (!g) return
      if (s.points.length) {
        // Remove selected points; drop contours that fall under 3 points.
        const byContour = new Map<number, Set<number>>()
        for (const key of s.points) {
          const [ci, pi] = key.split(':').map(Number)
          if (!byContour.has(ci)) byContour.set(ci, new Set())
          byContour.get(ci)!.add(pi)
        }
        const keep: FontContour[] = []
        g.contours.forEach((c, ci) => {
          const dead = byContour.get(ci)
          if (!dead) { keep.push(c); return }
          const rest = c.filter((_, pi) => !dead.has(pi))
          if (rest.length >= 3) keep.push(rest)
        })
        g.contours = keep
      } else {
        const dead = new Set(s.contours)
        g.contours = g.contours.filter((_, i) => !dead.has(i))
      }
    })
    setSel({ contours: [], points: [] })
  }, [cp, commit])

  const selectAll = useCallback(() => {
    const g = cp != null && fontRef.current ? fontRef.current.glyphs[String(cp)] : null
    if (!g) return
    setSel({ contours: g.contours.map((_, i) => i), points: [] })
  }, [cp])

  const nudgeSel = useCallback((dx: number, dy: number) => {
    if (cp == null) return
    const s = selRef.current
    if (!s.points.length && !s.contours.length) return
    commit(f => {
      const g = f.glyphs[String(cp)]
      if (!g) return
      const movePoint = (p: FontGlyphPoint) => {
        p.x += dx; p.y += dy
        if (p.hIn)  p.hIn  = [p.hIn[0] + dx,  p.hIn[1] + dy]
        if (p.hOut) p.hOut = [p.hOut[0] + dx, p.hOut[1] + dy]
      }
      if (s.points.length) {
        for (const key of s.points) {
          const [ci, pi] = key.split(':').map(Number)
          const p = g.contours[ci]?.[pi]
          if (p) movePoint(p)
        }
      } else {
        for (const ci of s.contours) g.contours[ci]?.forEach(movePoint)
      }
    })
  }, [cp, commit])

  // ── Advanced vector ops (ported from Apex) ────────────────────────────────────

  /** Replaces the target contours (selection, else all) through `fn`. */
  const applyToTargets = useCallback((fn: (targets: FontContour[]) => FontContour[]) => {
    if (cp == null) return
    const g = fontRef.current?.glyphs[String(cp)]
    if (!g || !g.contours.length) return
    const idxs = selectedContourIdxs()
    const target = idxs.length ? idxs : g.contours.map((_, i) => i)
    commit(f => {
      const gg = f.glyphs[String(cp)]
      if (!gg) return
      const res = fn(target.map(i => gg.contours[i]).filter(Boolean))
      if (!res) return
      const dead = new Set(target)
      gg.contours = gg.contours.filter((_, i) => !dead.has(i)).concat(res)
    })
    setSel({ contours: [], points: [] })
  }, [cp, commit, selectedContourIdxs])

  const pathfinderSel = useCallback((op: PathfinderOp) => {
    applyToTargets(targets => {
      if (op !== 'union' && targets.length < 2) return targets
      const a = op === 'union' ? targets : [targets[0]]
      const b = op === 'union' ? [] : targets.slice(1)
      return pathfinderContours(a, b, op) ?? targets
    })
  }, [applyToTargets])

  const simplifySel = useCallback(() => {
    const eps = Math.max(1, (fontRef.current?.unitsPerEm ?? 1000) / 250)
    applyToTargets(targets => targets.map(c => simplifyContour(c, eps)))
  }, [applyToTargets])

  const smoothSel = useCallback(() => {
    applyToTargets(targets => targets.map(smoothContour))
  }, [applyToTargets])

  const offsetSel = useCallback((d: number) => {
    applyToTargets(targets => offsetContours(targets, d))
  }, [applyToTargets])

  const rotateSel = useCallback((dir: 1 | -1) => {
    applyToTargets(targets => {
      const b = contoursBounds(targets)
      if (!b) return targets
      const cx = (b.minX + b.maxX) / 2, cy = (b.minY + b.maxY) / 2
      // y-up: dir=1 → 90° clockwise, dir=-1 → counter-clockwise.
      const rot = (x: number, y: number): [number, number] =>
        dir === 1 ? [Math.round(cx + (y - cy)), Math.round(cy - (x - cx))]
                  : [Math.round(cx - (y - cy)), Math.round(cy + (x - cx))]
      return targets.map(c => c.map(p => {
        const [x, y] = rot(p.x, p.y)
        return {
          x, y,
          ...(p.hIn  ? { hIn:  rot(p.hIn[0],  p.hIn[1])  } : {}),
          ...(p.hOut ? { hOut: rot(p.hOut[0], p.hOut[1]) } : {}),
        }
      }))
    })
  }, [applyToTargets])

  const closePen = useCallback(() => {
    const pts = penRef.current
    if (cp == null || !pts || pts.length < 2) { setPenPts(null); return }
    commit(f => { ensureGlyph(f, cp).contours.push(pts) })
    setPenPts(null)
    setPenMouse(null)
  }, [cp, commit, ensureGlyph])

  return { closePen, togglePointSmooth, insertPointOnSegment, rotateSel, pathfinderSel, simplifySel, smoothSel, offsetSel, deleteSel, deletePointAt, selectAll, copyGlyphAt, pasteIntoGlyphAt, clearGlyphAt, nudgeSel }
}
