import type { TFunction } from 'i18next'
import { Trash2, FlipHorizontal, FlipVertical, Copy, ClipboardPaste, RefreshCw } from 'lucide-react'
import { type FontData, type FontGlyph } from '../../api'
import { C, SECTIONS, charLabel } from './constants'
import { NumRow, TextRow } from './rows'
import { KerningPanel } from './KerningPanel'
import { PreviewPanel } from './PreviewPanel'
import { GlyphCell } from './GlyphCell'

export interface BuildFontPanelsProps {
  t: TFunction<"paintsharp", undefined>
  font: FontData
  view: number | "grid"
  openGlyph: (code: number) => void
  onGlyphCellContextMenu: (e: React.MouseEvent, code: number) => void
  cp: number | null
  glyph: FontGlyph | null
  advance: number
  commit: (mut: (f: FontData) => void) => void
  ensureGlyph: (f: FontData, code: number) => FontGlyph
  lsb: number
  rsb: number
  flipSel: (axis: "h" | "v") => void
  copySel: () => void
  pasteSel: () => void
  reverseSel: () => void
  clearGlyph: () => void
}

export function buildFontPanels(p: BuildFontPanelsProps) {
  const { t, font, view, openGlyph, onGlyphCellContextMenu, cp, glyph, advance, commit, ensureGlyph, lsb, rsb, flipSel, copySel, pasteSel, reverseSel, clearGlyph } = p
const fontPanels = {
    glyphs: { label: t('font_panel_glyphs'), render: () => (
      <div className="p-2 overflow-y-auto h-full">
        {SECTIONS.map(sec => (
          <div key={sec.key} className="mb-2">
            <div className="text-[10px] uppercase tracking-wide px-0.5 pb-1" style={{ color: C.textDim }}>
              {t(sec.key)}
            </div>
            <div className="flex flex-wrap gap-1">
              {sec.cps.map(code => (
                <GlyphCell key={code} font={font} cp={code} size={30}
                           active={view === code} onOpen={openGlyph}
                           onContextMenu={onGlyphCellContextMenu} />
              ))}
            </div>
          </div>
        ))}
      </div>
    ) },
    properties: { label: t('font_panel_props'), render: () => (
      <div className="p-2 flex flex-col gap-3 overflow-y-auto h-full">
        {cp != null && (
          <>
            <div className="flex items-center gap-2">
              <div className="w-10 h-10 rounded flex items-center justify-center text-xl font-medium flex-shrink-0"
                   style={{ background: '#252525', border: `1px solid ${C.border}`, color: C.text }}>
                {charLabel(cp)}
              </div>
              <div className="min-w-0">
                <div className="text-xs" style={{ color: C.text }}>{t('font_glyph')}</div>
                <div className="text-[10px]" style={{ color: C.textDim }}>
                  {t('font_unicode')} U+{cp.toString(16).toUpperCase().padStart(4, '0')}
                  {' · '}{t('font_contours')}: {glyph?.contours.length ?? 0}
                </div>
              </div>
            </div>
            <div className="flex flex-col gap-1.5">
              <div className="text-[10px] uppercase tracking-wide" style={{ color: C.textDim }}>{t('font_metrics')}</div>
              <NumRow label={t('font_advance')} value={Math.round(advance)} min={0}
                onCommit={v => commit(f => { ensureGlyph(f, cp).advance = v })} />
              <NumRow label={t('font_lsb')} value={lsb}
                onCommit={v => {
                  const delta = v - lsb
                  if (!delta || !glyph) return
                  commit(f => {
                    f.glyphs[String(cp)]?.contours.forEach(c => c.forEach(p => {
                      p.x += delta
                      if (p.hIn)  p.hIn  = [p.hIn[0] + delta,  p.hIn[1]]
                      if (p.hOut) p.hOut = [p.hOut[0] + delta, p.hOut[1]]
                    }))
                  })
                }} />
              <NumRow label={t('font_rsb')} value={rsb}
                onCommit={v => {
                  const delta = v - rsb
                  if (!delta) return
                  commit(f => { const g = ensureGlyph(f, cp); g.advance = Math.max(0, g.advance + delta) })
                }} />
            </div>
            <div className="flex flex-col gap-1.5">
              <div className="text-[10px] uppercase tracking-wide" style={{ color: C.textDim }}>{t('font_ops')}</div>
              <div className="grid grid-cols-2 gap-1">
                {[
                  { label: t('font_flip_h'), icon: FlipHorizontal, fn: () => flipSel('h') },
                  { label: t('font_flip_v'), icon: FlipVertical,   fn: () => flipSel('v') },
                  { label: t('font_glyph_copy'),  icon: Copy,           fn: copySel },
                  { label: t('font_glyph_paste'), icon: ClipboardPaste, fn: pasteSel },
                  { label: t('font_reverse_contours'), icon: RefreshCw, fn: reverseSel },
                  { label: t('font_glyph_clear'), icon: Trash2,         fn: clearGlyph },
                ].map(({ label, icon: Icon, fn }) => (
                  <button key={label} onClick={fn} title={label}
                    className="flex items-center gap-1.5 px-2 py-1.5 rounded text-[10px] text-left transition-colors hover:bg-white/10"
                    style={{ background: '#2a2a2a', color: C.text }}>
                    <Icon size={11} className="flex-shrink-0" /> <span className="truncate">{label}</span>
                  </button>
                ))}
              </div>
            </div>
            <div className="h-px" style={{ background: C.border }} />
          </>
        )}
        <div className="flex flex-col gap-1.5">
          <div className="text-[10px] uppercase tracking-wide" style={{ color: C.textDim }}>{t('font_info')}</div>
          <TextRow label={t('font_family')} value={font.familyName}
                   onCommit={v => commit(f => { f.familyName = v })} />
          <TextRow label={t('font_style')} value={font.styleName}
                   onCommit={v => commit(f => { f.styleName = v })} />
          <NumRow label={t('font_upem')} value={font.unitsPerEm} min={16} max={16384}
                  onCommit={v => commit(f => { f.unitsPerEm = v })} />
          <NumRow label={t('font_ascender')} value={font.ascender} min={1}
                  onCommit={v => commit(f => { f.ascender = v })} />
          <NumRow label={t('font_descender')} value={font.descender} max={-1}
                  onCommit={v => commit(f => { f.descender = v })} />
          <NumRow label={t('font_capheight')} value={font.capHeight} min={1}
                  onCommit={v => commit(f => { f.capHeight = v })} />
          <NumRow label={t('font_xheight')} value={font.xHeight} min={1}
                  onCommit={v => commit(f => { f.xHeight = v })} />
        </div>
      </div>
    ) },
    preview: { label: t('font_panel_preview'), render: () => <PreviewPanel font={font} t={t} /> },
    kerning: { label: t('font_panel_kerning'), render: () => <KerningPanel font={font} commit={commit} t={t} /> },
  }

  return { fontPanels }
}
