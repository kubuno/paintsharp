import type { RefObject, Dispatch, SetStateAction } from 'react'
import type { TFunction } from 'i18next'
import { useCallback, useEffect } from 'react'
import { X } from 'lucide-react'
import { type FontContour, type FontData, type FontGlyph } from '../../api'
import { useContextMenu, type CtxItem } from '../../ui'
import { contoursBounds, type PathfinderOp } from '../fontGeometry'
import { C, Tool, CanvasState, MetricKey, METRIC_LABELS } from './constants'

export interface UseFontContextMenusProps {
  t: TFunction<"paintsharp", undefined>
  cutSel: () => void
  copySel: () => void
  pasteSel: () => void
  clipboardRef: RefObject<FontContour[] | null>
  duplicateSel: () => void
  flipSel: (axis: "h" | "v") => void
  rotateSel: (dir: 1 | -1) => void
  reverseSel: () => void
  pathfinderSel: (op: PathfinderOp) => void
  simplifySel: () => void
  smoothSel: () => void
  offsetSel: (d: number) => void
  deleteSel: () => void
  canvasRef: RefObject<HTMLCanvasElement | null>
  fontRef: RefObject<FontData | null>
  cp: number | null
  hitMetric: (sy: number) => MetricKey | null
  toScreen: (x: number, y: number, c?: CanvasState) => [number, number]
  advanceRef: RefObject<number>
  hitPoint: (sx: number, sy: number) => { ci: number; pi: number; } | null
  hitContour: (sx: number, sy: number) => number | null
  commit: (mut: (f: FontData) => void) => void
  ensureGlyph: (f: FontData, code: number) => FontGlyph
  toolRef: RefObject<Tool>
  selRef: RefObject<{ contours: number[]; points: string[]; }>
  setSel: Dispatch<SetStateAction<{ contours: number[]; points: string[]; }>>
  togglePointSmooth: (ci: number, pi: number) => void
  deletePointAt: (ci: number, pi: number) => void
  hitSegment: (sx: number, sy: number) => { ci: number; pi: number; t: number; } | null
  insertPointOnSegment: (ci: number, pi: number, tt: number) => void
  undo: () => void
  redo: () => void
  selectAll: () => void
  showFill: boolean
  setShowFill: Dispatch<SetStateAction<boolean>>
  showGrid: boolean
  setShowGrid: Dispatch<SetStateAction<boolean>>
  snapOn: boolean
  setSnapOn: Dispatch<SetStateAction<boolean>>
  centerGlyph: (adv: number) => void
  clearGlyph: () => void
  openGlyph: (code: number) => void
  copyGlyphAt: (code: number) => void
  pasteIntoGlyphAt: (code: number) => void
  clearGlyphAt: (code: number) => void
  closeTab: (code: number) => void
  setOpenTabs: Dispatch<SetStateAction<number[]>>
  setView: Dispatch<SetStateAction<number | "grid">>
  zoomAt: (sx: number, sy: number, factor: number) => void
}

export function useFontContextMenus(p: UseFontContextMenusProps) {
  const { t, cutSel, copySel, pasteSel, clipboardRef, duplicateSel, flipSel, rotateSel, reverseSel, pathfinderSel, simplifySel, smoothSel, offsetSel, deleteSel, canvasRef, fontRef, cp, hitMetric, toScreen, advanceRef, hitPoint, hitContour, commit, ensureGlyph, toolRef, selRef, setSel, togglePointSmooth, deletePointAt, hitSegment, insertPointOnSegment, undo, redo, selectAll, showFill, setShowFill, showGrid, setShowGrid, snapOn, setSnapOn, centerGlyph, clearGlyph, openGlyph, copyGlyphAt, pasteIntoGlyphAt, clearGlyphAt, closeTab, setOpenTabs, setView, zoomAt } = p
const ctxMenu = useContextMenu()

  /** Contour-level items, shared by the canvas menu (a contour is selected). */
  const contourItems = useCallback((multi: boolean): CtxItem[] => [
    { label: t('apex_ctx_cut'),    onClick: cutSel,       shortcut: 'Ctrl+X' },
    { label: t('font_glyph_copy'), onClick: copySel,      shortcut: 'Ctrl+C' },
    { label: t('font_glyph_paste'), onClick: pasteSel,    shortcut: 'Ctrl+V', disabled: !clipboardRef.current?.length },
    { label: t('apex_duplicate'),  onClick: duplicateSel, shortcut: 'Ctrl+D' },
    'sep',
    { label: t('font_flip_h'),      onClick: () => flipSel('h') },
    { label: t('font_flip_v'),      onClick: () => flipSel('v') },
    { label: t('apex_rotate_cw'),   onClick: () => rotateSel(1) },
    { label: t('apex_rotate_ccw'),  onClick: () => rotateSel(-1) },
    { label: t('font_reverse_contours'), onClick: reverseSel },
    'sep',
    ...(multi ? [
      { label: t('apex_pf_union'),     onClick: () => pathfinderSel('union') } as CtxItem,
      { label: t('apex_pf_subtract'),  onClick: () => pathfinderSel('subtract') } as CtxItem,
      { label: t('apex_pf_intersect'), onClick: () => pathfinderSel('intersect') } as CtxItem,
      { label: t('apex_pf_exclude'),   onClick: () => pathfinderSel('exclude') } as CtxItem,
      'sep' as CtxItem,
    ] : []),
    { label: t('apex_path_simplify'),   onClick: simplifySel },
    { label: t('apex_path_smooth'),     onClick: smoothSel },
    { label: t('apex_path_offset_out'), onClick: () => offsetSel(10) },
    { label: t('apex_path_offset_in'),  onClick: () => offsetSel(-10) },
    'sep',
    { label: t('font_delete_selection'), onClick: deleteSel, danger: true, shortcut: 'Suppr' },
  ], [t, cutSel, copySel, pasteSel, duplicateSel, flipSel, rotateSel, reverseSel,
      pathfinderSel, simplifySel, smoothSel, offsetSel, deleteSel])

  const onCanvasContextMenu = useCallback((e: React.MouseEvent<HTMLCanvasElement>) => {
    e.preventDefault()
    const canvas = canvasRef.current
    const f = fontRef.current
    if (!canvas || !f || cp == null) return
    const rect = canvas.getBoundingClientRect()
    const sx = e.clientX - rect.left, sy = e.clientY - rect.top
    const hasClip = !!clipboardRef.current?.length

    // A guide under the cursor gets its own menu (reset / align on the em box).
    const mkey = hitMetric(sy)
    const [advSx] = toScreen(advanceRef.current, 0)
    const onAdvance = Math.abs(advSx - sx) <= 5
    if ((mkey || onAdvance) && !hitPoint(sx, sy) && hitContour(sx, sy) == null) {
      const b = contoursBounds(f.glyphs[String(cp)]?.contours ?? [])
      ctxMenu.open(e, onAdvance
        ? [
            { label: t('font_ctx_advance_fit'), onClick: () => commit(ff => {
                const bb = contoursBounds(ff.glyphs[String(cp)]?.contours ?? [])
                if (bb) ensureGlyph(ff, cp).advance = Math.max(0, Math.round(bb.maxX + bb.minX))
              }), disabled: !b },
            { label: t('font_ctx_advance_em'), onClick: () => commit(ff => { ensureGlyph(ff, cp).advance = ff.unitsPerEm }) },
          ]
        : [
            { label: `${t(METRIC_LABELS[mkey!])} - ${Math.round(f[mkey!])}`, onClick: () => {}, disabled: true },
            'sep',
            { label: t('font_ctx_metric_reset'), onClick: () => commit(ff => {
                const u = ff.unitsPerEm || 1000
                const defs: Record<MetricKey, number> = {
                  ascender: Math.round(u * 0.8), capHeight: Math.round(u * 0.7),
                  xHeight: Math.round(u * 0.5), descender: -Math.round(u * 0.2),
                }
                ff[mkey!] = defs[mkey!]
              }) },
          ])
      return
    }

    // Point (node tool) → point items first, then the contour ones.
    const hp = toolRef.current === 'node' ? hitPoint(sx, sy) : null
    if (hp) {
      const key = `${hp.ci}:${hp.pi}`
      if (!selRef.current.points.includes(key)) setSel({ contours: [], points: [key] })
      const pt = f.glyphs[String(cp)]?.contours[hp.ci]?.[hp.pi]
      ctxMenu.open(e, [
        { label: pt?.hIn || pt?.hOut ? t('font_ctx_make_corner') : t('font_ctx_make_smooth'),
          onClick: () => togglePointSmooth(hp.ci, hp.pi) },
        { label: t('font_ctx_delete_point'), onClick: () => deletePointAt(hp.ci, hp.pi), danger: true },
        'sep',
        ...contourItems(false),
      ])
      return
    }

    // Segment (node tool) → insert a point here.
    const seg = toolRef.current === 'node' ? hitSegment(sx, sy) : null
    if (seg) {
      setSel({ contours: [seg.ci], points: [] })
      ctxMenu.open(e, [
        { label: t('font_ctx_insert_point'), onClick: () => insertPointOnSegment(seg.ci, seg.pi, seg.t) },
        'sep',
        ...contourItems(false),
      ])
      return
    }

    const ci = hitContour(sx, sy)
    if (ci != null) {
      const already = selRef.current.contours.includes(ci)
      if (!already) setSel({ contours: [ci], points: [] })
      const multi = already && selRef.current.contours.length > 1
      ctxMenu.open(e, contourItems(multi))
      return
    }

    // Empty canvas.
    ctxMenu.open(e, [
      { label: t('menu_undo'), onClick: undo, shortcut: 'Ctrl+Z' },
      { label: t('menu_redo'), onClick: redo, shortcut: 'Ctrl+Y' },
      'sep',
      { label: t('font_glyph_paste'), onClick: pasteSel, shortcut: 'Ctrl+V', disabled: !hasClip },
      { label: t('font_select_all'),  onClick: selectAll, shortcut: 'Ctrl+A' },
      'sep',
      { label: `${showFill ? '✓ ' : ''}${t('font_toggle_fill')}`, onClick: () => setShowFill(v => !v) },
      { label: `${showGrid ? '✓ ' : ''}${t('font_toggle_grid')}`, onClick: () => setShowGrid(v => !v) },
      { label: `${snapOn ? '✓ ' : ''}${t('font_snap_toggle')}`,   onClick: () => setSnapOn(v => !v) },
      'sep',
      { label: t('font_fit'), onClick: () => centerGlyph(advanceRef.current) },
      { label: t('font_glyph_clear'), onClick: clearGlyph, danger: true },
    ])
  }, [cp, ctxMenu, t, toScreen, hitMetric, hitPoint, hitContour, hitSegment, contourItems, commit,
      ensureGlyph, togglePointSmooth, deletePointAt, insertPointOnSegment, undo, redo, pasteSel,
      selectAll, clearGlyph, centerGlyph, showFill, showGrid, snapOn])

  /** Context menu on a glyph cell (overview grid & glyphs panel). */
  const onGlyphCellContextMenu = useCallback((e: React.MouseEvent, code: number) => {
    e.preventDefault()
    const g = fontRef.current?.glyphs[String(code)]
    const drawn = !!g && g.contours.length > 0
    ctxMenu.open(e, [
      { label: t('font_ctx_open'), onClick: () => openGlyph(code) },
      'sep',
      { label: t('font_ctx_copy_glyph'),  onClick: () => copyGlyphAt(code), disabled: !drawn },
      { label: t('font_ctx_paste_glyph'), onClick: () => pasteIntoGlyphAt(code), disabled: !clipboardRef.current?.length },
      'sep',
      { label: t('font_glyph_clear'), onClick: () => clearGlyphAt(code), disabled: !drawn, danger: true },
    ])
  }, [ctxMenu, t, openGlyph, copyGlyphAt, pasteIntoGlyphAt, clearGlyphAt])

  /** Context menu on a bottom tab. */
  const onTabContextMenu = useCallback((e: React.MouseEvent, code: number) => {
    e.preventDefault()
    ctxMenu.open(e, [
      { label: t('font_ctx_close_tab'), onClick: () => closeTab(code) },
      { label: t('font_ctx_close_others'), onClick: () => { setOpenTabs([code]); setView(code) } },
      { label: t('font_ctx_close_all'), onClick: () => { setOpenTabs([]); setView('grid') } },
    ])
  }, [ctxMenu, t, closeTab])

  // Wheel zoom (non-passive so we can prevent the page scroll).
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || cp == null) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      const rect = canvas.getBoundingClientRect()
      zoomAt(e.clientX - rect.left, e.clientY - rect.top, e.deltaY < 0 ? 1.12 : 1 / 1.12)
    }
    canvas.addEventListener('wheel', onWheel, { passive: false })
    return () => canvas.removeEventListener('wheel', onWheel)
  }, [cp, zoomAt])

  return { onGlyphCellContextMenu, onTabContextMenu, onCanvasContextMenu, ctxMenu }
}
