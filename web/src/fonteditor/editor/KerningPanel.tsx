import { useEffect, useRef, useState } from 'react'
import { X } from 'lucide-react'
import type { TFunction } from 'i18next'
import { type FontData } from '../../api'
import { useContextMenu } from '../../ui'
import { buildGlyphPath } from '../fontGeometry'
import { C } from './constants'

// ── Kerning panel ───────────────────────────────────────────────────────────────
export function KerningPanel({ font, commit, t }: {
  font: FontData
  commit: (mut: (f: FontData) => void) => void
  t: TFunction
}) {
  const [left, setLeft] = useState('A')
  const [right, setRight] = useState('V')
  const [value, setValue] = useState(-50)
  const ref = useRef<HTMLCanvasElement>(null)
  const ctxMenu = useContextMenu()

  const lcp = left.codePointAt(0), rcp = right.codePointAt(0)

  // Live preview of the pair with the pending value applied.
  useEffect(() => {
    const canvas = ref.current
    if (!canvas || lcp == null || rcp == null) return
    const w = 200, h = 84, size = 64
    const dpr = window.devicePixelRatio || 1
    canvas.width = w * dpr; canvas.height = h * dpr
    canvas.style.width = `${w}px`; canvas.style.height = `${h}px`
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, w, h)
    const upem = font.unitsPerEm || 1000
    const scale = size / upem
    let pen = 16
    const baseline = h * 0.78
    for (const [i, cp] of [lcp, rcp].entries()) {
      const g = font.glyphs[String(cp)]
      if (g && g.contours.length > 0) {
        const path = buildGlyphPath(g.contours, (x, y) => [pen + x * scale, baseline - y * scale])
        ctx.fillStyle = C.text
        ctx.fill(path, 'evenodd')
        pen += (g.advance ?? upem * 0.5) * scale
      } else {
        ctx.fillStyle = 'rgba(142,142,142,0.4)'
        ctx.font = `${size}px system-ui, sans-serif`
        ctx.fillText(String.fromCodePoint(cp), pen, baseline)
        pen += size * 0.55
      }
      if (i === 0) pen += value * scale
    }
  }, [font, lcp, rcp, value])

  const chInput = (v: string, set: (s: string) => void, label: string) => (
    <label className="flex flex-col gap-0.5 text-[10px]" style={{ color: C.textDim }}>
      {label}
      <input value={v} maxLength={2}
             onChange={e => set([...e.target.value].slice(-1).join(''))}
             className="w-10 h-7 text-center text-xs rounded outline-none"
             style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
    </label>
  )

  return (
    <div className="flex flex-col gap-2 p-2 h-full overflow-y-auto">
      <div className="flex items-end gap-2">
        {chInput(left, setLeft, t('font_kern_left'))}
        {chInput(right, setRight, t('font_kern_right'))}
        <label className="flex flex-col gap-0.5 text-[10px] flex-1" style={{ color: C.textDim }}>
          {t('font_kern_value')}
          <input type="number" value={value} onChange={e => setValue(Math.round(+e.target.value) || 0)}
                 className="w-full h-7 text-center text-xs rounded outline-none"
                 style={{ background: '#252525', color: C.text, border: `1px solid ${C.border}` }} />
        </label>
      </div>
      <div className="rounded self-start max-w-full overflow-hidden"
           style={{ background: '#181818', border: `1px solid ${C.border}` }}>
        <canvas ref={ref} className="block max-w-full" />
      </div>
      <button
        disabled={lcp == null || rcp == null}
        onClick={() => {
          if (lcp == null || rcp == null) return
          commit(f => {
            f.kerning = f.kerning.filter(k => !(k.left === lcp && k.right === rcp))
            if (value !== 0) f.kerning.push({ left: lcp, right: rcp, value })
          })
        }}
        className="px-2 py-1.5 rounded text-[11px]"
        style={{ background: C.accent, color: '#fff' }}
      >
        {t('font_kern_add')}
      </button>
      <div className="h-px" style={{ background: C.border }} />
      {font.kerning.length === 0 && (
        <p className="text-[11px] text-center py-2" style={{ color: C.textDim }}>{t('font_kern_empty')}</p>
      )}
      {font.kerning.map((k, i) => {
        const edit = () => { setLeft(String.fromCodePoint(k.left)); setRight(String.fromCodePoint(k.right)); setValue(k.value) }
        const remove = () => commit(f => { f.kerning.splice(i, 1) })
        return (
          <div key={`${k.left}:${k.right}`} className="flex items-center gap-2 px-1 py-0.5 rounded hover:bg-white/5"
               onContextMenu={e => ctxMenu.open(e, [
                 { label: t('font_kern_edit'), onClick: edit },
                 { label: t('font_kern_tighten'), onClick: () => commit(f => { const p = f.kerning[i]; if (p) p.value -= 10 }) },
                 { label: t('font_kern_loosen'),  onClick: () => commit(f => { const p = f.kerning[i]; if (p) p.value += 10 }) },
                 'sep',
                 { label: t('font_kern_remove'), onClick: remove, danger: true },
               ])}>
            <button className="text-xs flex-1 text-left" style={{ color: C.text }} onClick={edit}>
              {String.fromCodePoint(k.left)}{String.fromCodePoint(k.right)}
              <span className="ml-2 text-[11px]" style={{ color: C.textDim }}>{k.value}</span>
            </button>
            <button title={t('font_kern_remove')} onClick={remove}
                    className="w-5 h-5 rounded flex items-center justify-center hover:bg-white/10"
                    style={{ color: C.textDim }}>
              <X size={11} />
            </button>
          </div>
        )
      })}
      {ctxMenu.menu}
    </div>
  )
}
