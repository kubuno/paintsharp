import { useEffect, useRef, useState } from 'react'
import type { TFunction } from 'i18next'
import { type FontData } from '../../api'
import { buildGlyphPath } from '../fontGeometry'
import { C, range } from './constants'

// ── Text preview panel ──────────────────────────────────────────────────────────
// The canvas is sized from its OWN box (not the padded panel) and the text is
// word-wrapped with the font's real advances + kerning, so nothing ever spills
// out of the panel however narrow it gets.
export const PREVIEW_PAD = 10

export function PreviewPanel({ font, t }: { font: FontData; t: TFunction }) {
  const [text, setText] = useState('Abc 123')
  const [size, setSize] = useState(72)
  const ref = useRef<HTMLCanvasElement>(null)
  const hostRef = useRef<HTMLDivElement>(null)
  const [hostW, setHostW] = useState(0)

  // Track the canvas host width (the dock panel is resizable).
  useEffect(() => {
    const host = hostRef.current
    if (!host) return
    const ro = new ResizeObserver(() => setHostW(host.clientWidth))
    ro.observe(host)
    setHostW(host.clientWidth)
    return () => ro.disconnect()
  }, [])

  useEffect(() => {
    const canvas = ref.current
    if (!canvas || hostW <= 0) return
    const upem = font.unitsPerEm || 1000
    const scale = size / upem
    const kern = new Map(font.kerning.map(k => [`${k.left}:${k.right}`, k.value]))
    const missingW = upem * 0.45 * scale + 6          // tofu box + gap
    const advanceOf = (cp: number): number => {
      const g = font.glyphs[String(cp)]
      if (g && g.contours.length > 0) return (g.advance ?? upem * 0.5) * scale
      if (cp === 32) return (g?.advance ?? upem * 0.3) * scale
      return missingW
    }
    const kernOf = (a: number, b?: number) => (b == null ? 0 : (kern.get(`${a}:${b}`) ?? 0) * scale)

    // Word-wrap on the available width, keeping the author's explicit newlines.
    const avail = Math.max(40, hostW - PREVIEW_PAD * 2)
    const runW = (cps: number[]) =>
      cps.reduce((w, c, i) => w + advanceOf(c) + kernOf(c, cps[i + 1]), 0)
    const lines: number[][] = []
    for (const raw of text.split('\n')) {
      const words = raw.split(/(\s+)/).filter(w => w !== '')
      let cur: number[] = []
      for (const word of words) {
        const wcps = [...word].map(ch => ch.codePointAt(0)!)
        if (cur.length && runW([...cur, ...wcps]) > avail) {
          lines.push(cur)
          cur = /^\s+$/.test(word) ? [] : wcps      // a wrapped line never starts with a space
        } else cur.push(...wcps)
        // A single word longer than the line: hard-break it glyph by glyph.
        while (runW(cur) > avail && cur.length > 1) {
          const overflow: number[] = []
          while (cur.length > 1 && runW(cur) > avail) overflow.unshift(cur.pop()!)
          lines.push(cur)
          cur = overflow
        }
      }
      lines.push(cur)
    }

    const lineH = size * 1.35
    const w = hostW
    const h = Math.max(60, lines.length * lineH + size * 0.45)
    const dpr = window.devicePixelRatio || 1
    canvas.width = Math.round(w * dpr)
    canvas.height = Math.round(h * dpr)
    canvas.style.width = `${w}px`
    canvas.style.height = `${h}px`
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, w, h)

    let baseline = size * 1.05
    for (const cps of lines) {
      let pen = PREVIEW_PAD
      for (let i = 0; i < cps.length; i++) {
        const cp = cps[i]
        const g = font.glyphs[String(cp)]
        if (g && g.contours.length > 0) {
          const path = buildGlyphPath(g.contours, (x, y) => [pen + x * scale, baseline - y * scale])
          ctx.fillStyle = C.text
          ctx.fill(path, 'evenodd')
        } else if (cp !== 32) {
          // Missing glyph → tofu box.
          const bw = upem * 0.45 * scale, bh = (font.capHeight || upem * 0.7) * scale
          ctx.strokeStyle = 'rgba(142,142,142,0.5)'
          ctx.lineWidth = 1
          ctx.strokeRect(pen + 2, baseline - bh, bw, bh)
        }
        pen += advanceOf(cp) + kernOf(cp, cps[i + 1])
      }
      baseline += lineH
    }
  }, [font, text, size, hostW])

  return (
    <div className="flex flex-col gap-2 p-2 h-full overflow-y-auto overflow-x-hidden">
      <textarea
        value={text}
        onChange={e => setText(e.target.value)}
        placeholder={t('font_preview_placeholder')}
        rows={2}
        className="w-full text-sm px-2 py-1.5 rounded outline-none resize-y"
        style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }}
      />
      <label className="flex items-center gap-2 text-[11px]" style={{ color: C.textDim }}>
        <span className="flex-shrink-0">{t('font_preview_size')}</span>
        <input type="range" min={12} max={180} value={size} onChange={e => setSize(+e.target.value)}
               className="flex-1 min-w-0" style={{ accentColor: C.accent }} />
        <span className="w-7 text-right flex-shrink-0" style={{ color: C.text }}>{size}</span>
      </label>
      <div ref={hostRef} className="rounded w-full overflow-hidden"
           style={{ background: '#181818', border: `1px solid ${C.border}` }}>
        <canvas ref={ref} className="block max-w-full" />
      </div>
    </div>
  )
}
