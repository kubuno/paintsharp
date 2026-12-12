import { AlignLeft, AlignCenter, AlignRight, AlignStartVertical, AlignCenterVertical, AlignEndVertical, AlignHorizontalDistributeCenter, AlignVerticalDistributeCenter, BringToFront, ChevronUp, ChevronDown, SendToBack, FlipHorizontal, FlipVertical, Copy, Group, Ungroup, Trash2, Spline, Waypoints, PenTool } from 'lucide-react'
import { ColorField } from '../../../ui'
import { type VectorElement, type PathElement, type VectorPageData } from '../../../api'
import { Fragment, type CSSProperties, type Dispatch, type SetStateAction } from 'react'
import { type TFunction } from 'i18next'
import { BarButton, BarSlider, PathfinderGlyph, PropSection } from '../widgets'
import { C, Tool } from '../common'
import { BoolOp, PathfinderOp } from '../pathOps'
import { LibShape, SHAPE_DEFS, regenShapePoints, shapeParam } from '../shapes'
import { isRoundableShape, radiusHandleGeom } from '../geometry'
import { FreehandOpts } from '../embed'

export interface BuildOptionsBarsParams {
  align: (mode: "left" | "hcenter" | "right" | "top" | "vcenter" | "bottom") => void
  deleteSel: () => void
  distribute: (axis: "h" | "v") => void
  duplicateSel: () => void
  fhOpts: FreehandOpts
  flip: (axis: "h" | "v") => void
  groupSel: () => void
  offsetSel: (d: number) => void
  outlineStrokeSel: () => void
  pageData: VectorPageData
  pathfinder: (op: BoolOp) => void
  pathfinderX: (op: PathfinderOp) => void
  propBtnCls: "flex items-center justify-center rounded transition-colors hover:brightness-150"
  propBtnStyle: CSSProperties
  reorder: (mode: "front" | "back" | "forward" | "backward") => void
  selectedIds: string[]
  setFhOpts: Dispatch<SetStateAction<FreehandOpts>>
  setTraceDlg: Dispatch<SetStateAction<string | null>>
  simplifySel: (eps?: number) => void
  smoothSel: () => void
  t: TFunction<"paintsharp", undefined>
  tool: Tool
  ungroupSel: () => void
  updateSelected: (patch: Partial<VectorElement>) => void
}

export function buildOptionsBars(p: BuildOptionsBarsParams) {
  const {
    align, deleteSel, distribute, duplicateSel, fhOpts, flip, groupSel, offsetSel, outlineStrokeSel, pageData,
    pathfinder, pathfinderX, propBtnCls, propBtnStyle, reorder, selectedIds, setFhOpts, setTraceDlg,
    simplifySel, smoothSel, t, tool, ungroupSel, updateSelected,
  } = p

  const alignSection = (
    <PropSection title={t('apex_section_align')}>
      <div className="px-2 pb-2 flex flex-wrap gap-1">
        {([
          ['left',    t('apex_align_left'),     AlignLeft],
          ['hcenter', t('apex_align_center_h'), AlignCenter],
          ['right',   t('apex_align_right'),    AlignRight],
          ['top',     t('apex_align_top'),      AlignStartVertical],
          ['vcenter', t('apex_align_center_v'), AlignCenterVertical],
          ['bottom',  t('apex_align_bottom'),   AlignEndVertical],
        ] as [string, string, React.FC<{size?:number}>][]).map(([m, title, Icon]) => (
          <button key={m} title={title} onClick={() => align(m as 'left')} className={propBtnCls} style={propBtnStyle}><Icon size={12} /></button>
        ))}
      </div>
    </PropSection>
  )
  const distributeSection = (
    <PropSection title={t('apex_section_distribute')}>
      <div className="px-2 pb-2 flex gap-1">
        <button title={t('apex_distribute_h')} onClick={() => distribute('h')} className={propBtnCls} style={propBtnStyle}><AlignHorizontalDistributeCenter size={12} /></button>
        <button title={t('apex_distribute_v')} onClick={() => distribute('v')} className={propBtnCls} style={propBtnStyle}><AlignVerticalDistributeCenter size={12} /></button>
      </div>
    </PropSection>
  )
  const arrangeSection = (
    <PropSection title={t('apex_section_arrange')}>
      <div className="px-2 pb-2 flex flex-wrap gap-1">
        {([
          [t('apex_bring_front'), BringToFront,    () => reorder('front')],
          [t('apex_bring_fwd'),   ChevronUp,       () => reorder('forward')],
          [t('apex_send_bwd'),    ChevronDown,     () => reorder('backward')],
          [t('apex_send_back'),   SendToBack,      () => reorder('back')],
          [t('apex_flip_h'),      FlipHorizontal,  () => flip('h')],
          [t('apex_flip_v'),      FlipVertical,    () => flip('v')],
          [t('apex_duplicate'),   Copy,            duplicateSel],
          [t('apex_group'),       Group,           groupSel],
          [t('apex_ungroup'),     Ungroup,         ungroupSel],
        ] as [string, React.FC<{size?:number}>, () => void][]).map(([title, Icon, fn]) => (
          <button key={title} title={title} onClick={fn} className={propBtnCls} style={propBtnStyle}><Icon size={12} /></button>
        ))}
      </div>
    </PropSection>
  )
  const deleteSection = (
    <div className="px-2 pt-1 pb-3">
      <button onClick={deleteSel} className="flex items-center gap-2 w-full px-2 py-1.5 rounded text-[11px] transition-colors" style={{ color: '#e84a4a', background: '#2a1a1a' }}>
        <Trash2 size={12} /> {t('apex_delete_element')}
      </button>
    </div>
  )

  // Freehand tool options (pencil / brush) - visible while the tool is active.
  // ── Contextual controls surfaced in the options bar (below the menu bar) ────────
  // These used to live in the right-hand Properties panel; they now appear in the
  // contextual toolbar depending on the active tool / selection.
  const barFreehand = (tool === 'pencil' || tool === 'brush') ? (
    <div className="flex items-center gap-3">
      <BarSlider label={t('apex_stabilizer')} min={0} max={100} value={fhOpts.stabilizer}
        onChange={v => setFhOpts(o => ({ ...o, stabilizer: v }))} fmt={v => `${Math.round(v)}`} />
      {tool === 'brush'
        ? <BarSlider label={t('apex_fh_size')} min={2} max={80} value={fhOpts.brushSize}
            onChange={v => setFhOpts(o => ({ ...o, brushSize: v }))} fmt={v => `${Math.round(v)}`} />
        : <BarSlider label={t('apex_fh_size')} min={1} max={30} value={fhOpts.pencilWidth}
            onChange={v => setFhOpts(o => ({ ...o, pencilWidth: v }))} fmt={v => `${Math.round(v)}`} />}
      {tool === 'brush' && (
        <BarSlider label={t('apex_fh_dynamics')} min={0} max={100} value={fhOpts.brushDynamics}
          onChange={v => setFhOpts(o => ({ ...o, brushDynamics: v }))} fmt={v => `${Math.round(v)}`} />
      )}
      <label className="flex items-center gap-1.5 flex-shrink-0" title={t('apex_fh_color')}>
        <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_fh_color')}</span>
        <ColorField t={t} C={C} width={28} height={22} color={fhOpts.color}
          onChange={hex => setFhOpts(o => ({ ...o, color: hex }))} />
      </label>
    </div>
  ) : null

  // Pathfinder: boolean operations (2+ selected non-text objects).
  const selNonText = selectedIds
    .map(id => pageData.elements.find(e => e.id === id))
    .filter((e): e is VectorElement => !!e && e.type !== 'text' && e.type !== 'group' && e.type !== 'image')
  const soloEl = selectedIds.length === 1 ? pageData.elements.find(e => e.id === selectedIds[0]) ?? null : null

  const barPathfinder = selNonText.length >= 2 ? (
    <div className="flex items-center gap-1">
      {([['union', t('apex_pf_union')], ['subtract', t('apex_pf_subtract')], ['intersect', t('apex_pf_intersect')], ['exclude', t('apex_pf_exclude')]] as [BoolOp, string][]).map(([op, label]) => (
        <button key={op} title={label} onClick={() => pathfinder(op)}
          className="h-7 w-9 rounded flex items-center justify-center transition-colors flex-shrink-0"
          style={{ background: C.toolbar }}
          onMouseEnter={e => { e.currentTarget.style.background = C.active }}
          onMouseLeave={e => { e.currentTarget.style.background = C.toolbar }}>
          <PathfinderGlyph op={op} />
        </button>
      ))}
      <div className="w-px h-5 mx-0.5 flex-shrink-0" style={{ background: C.border }} />
      {([['divide', t('apex_pfx_divide')], ['trim', t('apex_pfx_trim')], ['merge', t('apex_pfx_merge')], ['crop', t('apex_pfx_crop')], ['minusback', t('apex_pfx_minusback')]] as [PathfinderOp, string][]).map(([op, label]) => (
        <button key={op} title={label} onClick={() => pathfinderX(op)}
          className="h-7 px-2 rounded text-[11px] transition-colors flex-shrink-0"
          style={{ background: C.toolbar, color: C.text }}
          onMouseEnter={e => { e.currentTarget.style.background = C.active }}
          onMouseLeave={e => { e.currentTarget.style.background = C.toolbar }}>
          {label}
        </button>
      ))}
    </div>
  ) : null

  const shapePe = soloEl && soloEl.type === 'path' && (soloEl as PathElement).shape ? soloEl as PathElement : null
  const barShapeParams = shapePe ? (() => {
    type Row = { label: string; min: number; max: number; step: number; value: number; set: (v: number) => void; fmt: (v: number) => string }
    const rows: Row[] = []
    const int = (v: number) => `${Math.round(v)}`
    if (shapePe.shape === 'polygon') {
      rows.push({ label: t('apex_shape_sides'), min: 3, max: 40, step: 1, value: shapePe.sides ?? 6, fmt: int,
        set: v => { const s = Math.max(3, Math.min(100, Math.round(v))); updateSelected({ sides: s, points: regenShapePoints({ ...shapePe, sides: s }) } as Partial<VectorElement>) } })
    } else if (shapePe.shape === 'star') {
      rows.push({ label: t('apex_shape_points'), min: 3, max: 40, step: 1, value: shapePe.spikes ?? 5, fmt: int,
        set: v => { const s = Math.max(3, Math.min(100, Math.round(v))); updateSelected({ spikes: s, points: regenShapePoints({ ...shapePe, spikes: s }) } as Partial<VectorElement>) } })
      rows.push({ label: t('apex_shape_inner'), min: 5, max: 95, step: 1, value: Math.round((shapePe.innerRatio ?? 0.45) * 100), fmt: v => `${Math.round(v)}%`,
        set: v => { const r = Math.max(0.05, Math.min(0.95, v / 100)); updateSelected({ innerRatio: r, points: regenShapePoints({ ...shapePe, innerRatio: r }) } as Partial<VectorElement>) } })
    } else {
      for (const d of (SHAPE_DEFS[shapePe.shape as LibShape] ?? [])) {
        const isRatio = d.max <= 1
        rows.push({ label: t(d.label), min: d.min, max: d.max, step: d.step, value: shapeParam(shapePe, d.key),
          fmt: v => isRatio ? `${Math.round(v * 100)}%` : int(v),
          set: v => { const params = { ...(shapePe.params ?? {}), [d.key]: v }; updateSelected({ params, points: regenShapePoints({ ...shapePe, params }) } as Partial<VectorElement>) } })
      }
    }
    // Corner rounding - for the sharp-cornered shapes (polygon/star/trapezoid).
    if (isRoundableShape(shapePe.shape)) {
      const maxR = Math.round(radiusHandleGeom(shapePe)?.maxR ?? Math.min(shapePe.w, shapePe.h) / 2)
      rows.push({ label: t('apex_corner_radius'), min: 0, max: Math.max(1, maxR), step: 1,
        value: Math.round(shapePe.params?.cornerRadius ?? 0), fmt: int,
        set: v => { const params = { ...(shapePe.params ?? {}), cornerRadius: Math.round(v) }; updateSelected({ params, points: regenShapePoints({ ...shapePe, params }) } as Partial<VectorElement>) } })
    }
    if (!rows.length) return null
    return <div className="flex items-center gap-3">{rows.map((r, i) => (
      <BarSlider key={i} label={r.label} min={r.min} max={r.max} step={r.step} value={r.value} onChange={r.set} fmt={r.fmt} />
    ))}</div>
  })() : null

  const barImage = soloEl && soloEl.type === 'image' ? (
    <BarButton title={t('apex_trace_image')} label={t('apex_trace_image')} icon={<Spline size={12} />}
      onClick={() => setTraceDlg(soloEl.id)} />
  ) : null

  const barPathOps = (soloEl && soloEl.type !== 'text' && soloEl.type !== 'image') ? (
    <div className="flex items-center gap-1">
      {soloEl.type === 'path' && <>
        <BarButton title={t('apex_path_simplify')} label={t('apex_path_simplify')} icon={<Waypoints size={12} />} onClick={() => simplifySel()} />
        <BarButton title={t('apex_path_smooth')} label={t('apex_path_smooth')} icon={<Spline size={12} />} onClick={() => smoothSel()} />
      </>}
      {soloEl.stroke && soloEl.stroke.width > 0 && (
        <BarButton title={t('apex_path_outline')} label={t('apex_path_outline')} icon={<PenTool size={12} />} onClick={outlineStrokeSel} />
      )}
      <BarButton title={t('apex_path_offset_out')} icon={<span className="text-xs leading-none">＋</span>} onClick={() => offsetSel(5)} />
      <BarButton title={t('apex_path_offset_in')} icon={<span className="text-xs leading-none">－</span>} onClick={() => offsetSel(-5)} />
    </div>
  ) : null

  const barCtxParts = [barShapeParams, barPathfinder, barPathOps, barImage].filter(Boolean) as React.ReactNode[]
  const barContext: React.ReactNode = barFreehand ?? (barCtxParts.length ? (
    <div className="flex items-center gap-1">
      {barCtxParts.map((node, i) => (
        <Fragment key={i}>
          {i > 0 && <div className="w-px h-5 mx-1 flex-shrink-0" style={{ background: C.border }} />}
          {node}
        </Fragment>
      ))}
    </div>
  ) : null)
  return {
    alignSection, distributeSection, arrangeSection, deleteSection, barContext,
  }
}
