import { type CtxItem, ColorField } from '../../../ui'
import { FolderPlus, Group, Ungroup, Copy, Trash2, AlignLeft, AlignCenter, AlignRight, Waypoints } from 'lucide-react'
import { type VectorElement, type TextElement, type VectorPageData } from '../../../api'
import { Dropdown, RangeSlider, GradientField, Checkbox, FontSizeField } from '@ui'
import { type TFunction } from 'i18next'
import { type Dispatch, type SetStateAction, type RefObject } from 'react'
import { ROOT, childrenOf, descendantLeaves } from '../tree'
import { isContainer } from '../geometry'
import { CapIcon, JoinIcon, LayerRow, PropSection, updateEl } from '../widgets'
import { BLEND_MODES, C, Tool, apexFillToGradient, gradientToApexFill, noneTool } from '../common'

export interface BuildApexPanelsParams {
  alignSection: React.JSX.Element
  arrangeSection: React.JSX.Element
  collapsedGroups: Set<string>
  convertToPath: () => void
  ctx: { open: (e: { preventDefault: () => void; clientX: number; clientY: number; }, items: CtxItem[]) => void; close: () => void; menu: React.JSX.Element | null; }
  deleteSection: React.JSX.Element
  deleteSel: () => void
  distributeSection: React.JSX.Element
  dndDragId: RefObject<string | null>
  dndTarget: { id: string; zone: "before" | "after" | "inside"; } | null
  duplicateSel: () => void
  groupSel: () => void
  newFolder: () => void
  pageData: VectorPageData
  releaseSym: (ids?: string[]) => void
  renameDraft: string
  renameEl: (id: string, name: string) => void
  renamingId: string | null
  reorder: (mode: "front" | "back" | "forward" | "backward") => void
  reparent: (dragId: string, targetId: string, zone: "before" | "after" | "inside") => void
  selectedEl: VectorElement | null
  selectedIds: string[]
  selectFromPanel: (id: string, additive: boolean) => void
  setDndTarget: Dispatch<SetStateAction<{ id: string; zone: "before" | "after" | "inside"; } | null>>
  setPageData: Dispatch<SetStateAction<VectorPageData>>
  setRenameDraft: Dispatch<SetStateAction<string>>
  setRenamingId: Dispatch<SetStateAction<string | null>>
  setSymDlg: Dispatch<SetStateAction<boolean>>
  soloLayer: (id: string) => void
  t: TFunction<"paintsharp", undefined>
  toggleCollapse: (id: string) => void
  tool: Tool
  ungroupSel: () => void
  updateSelected: (patch: Partial<VectorElement>) => void
  updateText: (patch: Partial<TextElement>) => void
}

export function buildApexPanels(p: BuildApexPanelsParams) {
  const {
    alignSection, arrangeSection, collapsedGroups, convertToPath, ctx, deleteSection, deleteSel,
    distributeSection, dndDragId, dndTarget, duplicateSel, groupSel, newFolder, pageData, releaseSym,
    renameDraft, renameEl, renamingId, reorder, reparent, selectedEl, selectedIds, selectFromPanel,
    setDndTarget, setPageData, setRenameDraft, setRenamingId, setSymDlg, soloLayer, t, toggleCollapse, tool,
    ungroupSel, updateSelected, updateText,
  } = p


  const apexPanels = {
    layers: { label: t('apex_layers'), render: () => {
      const els = pageData.elements
      const rows: React.ReactNode[] = []
      const build = (parentId: string, depth: number) => {
        // Front-most (highest z) first, matching the canvas stacking top-down.
        for (const el of childrenOf(els, parentId).slice().reverse()) {
          if (el.symOf) continue                 // derived clones are hidden from the layer tree
          const isSym = el.type === 'symmetry'
          const isGroup = isContainer(el)        // groups AND symmetry containers nest/collapse
          const leaves = isGroup ? descendantLeaves(els, el.id).filter(l => !l.symOf) : []
          const selected = isSym
            ? selectedIds.includes(el.id)
            : el.type === 'group'
            ? leaves.length > 0 && leaves.every(l => selectedIds.includes(l.id))
            : selectedIds.includes(el.id)
          rows.push(
            <LayerRow
              key={el.id}
              el={el}
              depth={depth}
              selected={selected}
              isGroup={isGroup}
              collapsed={collapsedGroups.has(el.id)}
              renaming={renamingId === el.id}
              renameDraft={renameDraft}
              dnd={dndTarget?.id === el.id ? dndTarget.zone : null}
              onToggleCollapse={() => toggleCollapse(el.id)}
              onSelect={e => selectFromPanel(el.id, e.shiftKey || e.metaKey || e.ctrlKey)}
              onStartRename={() => { setRenamingId(el.id); setRenameDraft(el.name) }}
              onRenameDraft={setRenameDraft}
              onCommitRename={() => { if (renameDraft.trim()) renameEl(el.id, renameDraft.trim()); setRenamingId(null) }}
              onToggleVisible={e => e.altKey ? soloLayer(el.id) : updateEl(el.id, { visible: !el.visible }, setPageData)}
              onToggleLock={() => updateEl(el.id, { locked: !el.locked }, setPageData)}
              onContextMenuRow={e => {
                e.preventDefault(); e.stopPropagation()
                if (!selected) selectFromPanel(el.id, false)
                ctx.open(e, [
                  { label: t('apex_rename'), onClick: () => { setRenamingId(el.id); setRenameDraft(el.name) } },
                  { label: t('apex_duplicate'), onClick: duplicateSel, shortcut: 'Ctrl+D' },
                  'sep',
                  { label: t('apex_bring_front'), onClick: () => reorder('front') },
                  { label: t('apex_send_back'),   onClick: () => reorder('back') },
                  'sep',
                  { label: el.visible ? t('apex_layer_hide') : t('apex_layer_show'), onClick: () => updateEl(el.id, { visible: !el.visible }, setPageData) },
                  { label: el.locked ? t('apex_layer_unlock') : t('apex_layer_lock'), onClick: () => updateEl(el.id, { locked: !el.locked }, setPageData) },
                  'sep',
                  // Symmetry-container context actions.
                  ...(isSym ? [
                    { label: t('apex_sym_edit'), onClick: () => setSymDlg(true) } as CtxItem,
                    { label: t('apex_sym_release'), onClick: () => releaseSym([el.id]) } as CtxItem,
                    'sep' as CtxItem,
                  ] : [{ label: t('apex_sym_create'), onClick: () => setSymDlg(true) } as CtxItem]),
                  ...(selectedIds.length >= 2 ? [{ label: t('apex_group'), onClick: groupSel, shortcut: 'Ctrl+G' } as CtxItem] : []),
                  ...((el.parentId != null || el.type === 'group') ? [{ label: t('apex_ungroup'), onClick: ungroupSel, shortcut: 'Ctrl+Shift+G' } as CtxItem] : []),
                  { label: t('apex_delete_element'), onClick: deleteSel, danger: true, shortcut: 'Suppr' },
                ])
              }}
              onDragStartRow={() => { dndDragId.current = el.id }}
              onDragOverRow={e => {
                e.preventDefault()
                const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
                const rel = (e.clientY - r.top) / r.height
                const zone: 'before' | 'after' | 'inside' = isGroup
                  ? (rel < 0.3 ? 'before' : rel > 0.7 ? 'after' : 'inside')
                  : (rel < 0.5 ? 'before' : 'after')
                if (dndDragId.current && dndDragId.current !== el.id) setDndTarget({ id: el.id, zone })
              }}
              onDropRow={e => {
                e.preventDefault()
                const dragId = dndDragId.current
                if (dragId && dndTarget && dragId !== dndTarget.id) reparent(dragId, dndTarget.id, dndTarget.zone)
                setDndTarget(null); dndDragId.current = null
              }}
              onDragEndRow={() => { setDndTarget(null); dndDragId.current = null }}
            />,
          )
          if (isGroup && !collapsedGroups.has(el.id)) build(el.id, depth + 1)
        }
      }
      build(ROOT, 0)
      return (
        <div className="flex-1 overflow-y-auto flex flex-col">
          <div className="flex items-center gap-1 px-2 py-1 flex-shrink-0" style={{ borderBottom: `1px solid #2a2a2a` }}>
            <button title={t('apex_new_folder')} onClick={newFolder}
              className="flex items-center justify-center w-6 h-6 rounded hover:bg-white/10" style={{ color: C.textDim }}>
              <FolderPlus size={13} />
            </button>
            <button title={t('apex_group')} onClick={groupSel} disabled={selectedIds.length < 2}
              className="flex items-center justify-center w-6 h-6 rounded hover:bg-white/10 disabled:opacity-30" style={{ color: C.textDim }}>
              <Group size={13} />
            </button>
            <button title={t('apex_ungroup')} onClick={ungroupSel}
              className="flex items-center justify-center w-6 h-6 rounded hover:bg-white/10" style={{ color: C.textDim }}>
              <Ungroup size={13} />
            </button>
            <button title={t('apex_duplicate')} onClick={duplicateSel} disabled={!selectedIds.length}
              className="flex items-center justify-center w-6 h-6 rounded hover:bg-white/10 disabled:opacity-30" style={{ color: C.textDim }}>
              <Copy size={13} />
            </button>
            <div style={{ flex: 1 }} />
            <button title={t('apex_delete_element')} onClick={deleteSel} disabled={!selectedIds.length}
              className="flex items-center justify-center w-6 h-6 rounded hover:bg-white/10 disabled:opacity-30" style={{ color: '#e07a7a' }}>
              <Trash2 size={13} />
            </button>
          </div>
          <div className="flex-1 overflow-y-auto"
            onDragOver={e => { if (dndDragId.current) e.preventDefault() }}>
            {rows}
            {els.length === 0 && (
              <p className="text-[10px] px-3 py-4" style={{ color: C.textDim }}>{t('apex_no_elements')}</p>
            )}
          </div>
        </div>
      )
    } },
    properties: { label: selectedEl ? selectedEl.name : t('apex_properties'), render: () => (
      <>{selectedEl ? (
            <>
              <PropSection title={t('apex_section_transform')}>
                <div className="grid grid-cols-2 gap-1 px-2 pb-2">
                  {(['x','y','w','h'] as (keyof VectorElement)[]).map(k => (
                    <label key={k} className="flex flex-col gap-0.5">
                      <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{k.toUpperCase()}</span>
                      <input
                        type="number"
                        value={Math.round(selectedEl[k] as number)}
                        onChange={e => updateSelected({ [k]: Number(e.target.value) } as Partial<VectorElement>)}
                        className="w-full px-1.5 py-0.5 rounded text-[11px] outline-none"
                        style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                      />
                    </label>
                  ))}
                </div>
                <div className="grid grid-cols-2 gap-1 px-2 pb-2">
                  <label className="flex flex-col gap-0.5">
                    <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_rotation')}</span>
                    <input
                      type="number"
                      value={Math.round(selectedEl.rotation)}
                      onChange={e => updateSelected({ rotation: Number(e.target.value) })}
                      className="w-full px-1.5 py-0.5 rounded text-[11px] outline-none"
                      style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                    />
                  </label>
                  <label className="flex flex-col gap-0.5">
                    <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_opacity')}</span>
                    <input
                      type="number" min={0} max={100}
                      value={selectedEl.opacity}
                      onChange={e => updateSelected({ opacity: Number(e.target.value) })}
                      className="w-full px-1.5 py-0.5 rounded text-[11px] outline-none"
                      style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                    />
                  </label>
                </div>
                <div className="px-2 pb-2 flex flex-col gap-0.5">
                  <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_blend')}</span>
                  <Dropdown variant="dark" fontSize={11}
                    value={selectedEl.blend ?? 'source-over'}
                    onChange={v => updateSelected({ blend: v === 'source-over' ? undefined : v })}
                    options={BLEND_MODES.map(m => ({ value: m, label: t(`apex_blend_${m.replace(/-/g, '_')}` as 'apex_blend') }))}
                  />
                </div>
              </PropSection>

              <PropSection title={t('apex_section_fill')}>
                <div className="px-2 pb-2 flex flex-col gap-2">
                  <div className="flex items-center gap-2">
                    <Dropdown
                      variant="dark"
                      className="flex-1"
                      fontSize={11}
                      value={selectedEl.fill.type === 'radial-gradient' ? 'linear-gradient' : selectedEl.fill.type}
                      onChange={v => {
                        updateSelected({ fill:
                          v === 'none' ? { type: 'none' }
                          : v === 'linear-gradient' ? { type: 'linear-gradient', angle: 90, stops: [
                              { color: '#4a90d9', opacity: 100, position: 0 },
                              { color: '#9b59b6', opacity: 100, position: 1 },
                            ] }
                          : { type: 'solid', color: '#4a90d9', opacity: 100 } })
                      }}
                      options={[
                        { value: 'solid',           label: t('apex_fill_solid') },
                        { value: 'linear-gradient', label: t('apex_fill_gradient') },
                        { value: 'none',            label: t('apex_fill_none') },
                      ]}
                    />
                  </div>
                  {selectedEl.fill.type === 'solid' && (
                    <>
                      <div className="flex items-center gap-2">
                        <ColorField t={t} C={C} width={32} height={24} className="flex-shrink-0"
                          color={selectedEl.fill.color}
                          onChange={hex => updateSelected({ fill: { ...selectedEl.fill, color: hex } as typeof selectedEl.fill })}
                          leftTools={[noneTool(t('apex_fill_none'), false, () => updateSelected({ fill: { type: 'none' } }))]} />
                        <input
                          type="text"
                          value={selectedEl.fill.type === 'solid' ? selectedEl.fill.color : ''}
                          onChange={e => {
                            if (/^#[0-9a-fA-F]{6}$/.test(e.target.value))
                              updateSelected({ fill: { ...selectedEl.fill, color: e.target.value } as typeof selectedEl.fill })
                          }}
                          className="flex-1 px-1.5 py-0.5 rounded text-[11px] font-mono outline-none"
                          style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                        />
                      </div>
                      {/* Fill opacity - independent from the border opacity. */}
                      <label className="flex items-center gap-2">
                        <span className="text-[10px] uppercase flex-shrink-0" style={{ color: C.textDim, width: 54 }}>{t('apex_opacity')}</span>
                        <RangeSlider
                          min={0} max={100} className="flex-1"
                          accent={C.accent} trackColor="rgba(255,255,255,0.15)"
                          value={selectedEl.fill.opacity}
                          onChange={v => updateSelected({ fill: { ...selectedEl.fill, opacity: v } as typeof selectedEl.fill })}
                          aria-label={t('apex_opacity')}
                        />
                        <input
                          type="number" min={0} max={100}
                          value={Math.round(selectedEl.fill.opacity)}
                          onChange={e => updateSelected({ fill: { ...selectedEl.fill, opacity: Math.max(0, Math.min(100, Number(e.target.value))) } as typeof selectedEl.fill })}
                          className="w-14 px-1.5 py-0.5 rounded text-[11px] outline-none"
                          style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                        />
                      </label>
                    </>
                  )}
                  {(selectedEl.fill.type === 'linear-gradient' || selectedEl.fill.type === 'radial-gradient') && (
                    <GradientField t={t} C={C} height={28} className="w-full" style={{ width: '100%' }}
                      value={apexFillToGradient(selectedEl.fill)}
                      onChange={g => updateSelected({ fill: gradientToApexFill(g) })} />
                  )}
                </div>
              </PropSection>

              <PropSection title={t('apex_section_border')}>
                <div className="px-2 pb-2 flex flex-col gap-2">
                  <div className="flex items-center gap-2">
                    <Checkbox
                      variant="dark"
                      checked={!!selectedEl.stroke}
                      onChange={v => updateSelected({ stroke: v
                        ? { color: '#000000', opacity: 100, width: 1, dashArray: [] }
                        : null })}
                    />
                    <span className="text-[11px]" style={{ color: C.text }}>{t('apex_enable')}</span>
                  </div>
                  {selectedEl.stroke && (
                    <>
                      <div className="flex items-center gap-2">
                        <ColorField t={t} C={C} width={32} height={24} className="flex-shrink-0"
                          color={selectedEl.stroke.color}
                          onChange={hex => updateSelected({ stroke: { ...selectedEl.stroke!, color: hex } })}
                          leftTools={[noneTool(t('apex_fill_none'), false, () => updateSelected({ stroke: null }))]} />
                        <input
                          type="number" min={0} max={50} step={0.5}
                          value={selectedEl.stroke.width}
                          onChange={e => updateSelected({ stroke: { ...selectedEl.stroke!, width: Number(e.target.value) } })}
                          className="flex-1 px-1.5 py-0.5 rounded text-[11px] outline-none"
                          style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                          placeholder={t('apex_stroke_width')}
                        />
                      </div>
                      {/* Border opacity - independent from the fill opacity. */}
                      <label className="flex items-center gap-2">
                        <span className="text-[10px] uppercase flex-shrink-0" style={{ color: C.textDim, width: 54 }}>{t('apex_opacity')}</span>
                        <RangeSlider
                          min={0} max={100} className="flex-1"
                          accent={C.accent} trackColor="rgba(255,255,255,0.15)"
                          value={selectedEl.stroke.opacity}
                          onChange={v => updateSelected({ stroke: { ...selectedEl.stroke!, opacity: v } })}
                          aria-label={t('apex_opacity')}
                        />
                        <input
                          type="number" min={0} max={100}
                          value={Math.round(selectedEl.stroke.opacity)}
                          onChange={e => updateSelected({ stroke: { ...selectedEl.stroke!, opacity: Math.max(0, Math.min(100, Number(e.target.value))) } })}
                          className="w-14 px-1.5 py-0.5 rounded text-[11px] outline-none"
                          style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                        />
                      </label>
                      <Dropdown variant="dark" className="w-full" fontSize={11}
                        value={(() => { const d = selectedEl.stroke!.dashArray; return !d.length ? 'solid' : d[0] <= 2 ? 'dotted' : 'dashed' })()}
                        onChange={v => updateSelected({ stroke: { ...selectedEl.stroke!,
                          dashArray: v === 'solid' ? [] : v === 'dotted' ? [1, 3] : [8, 5] } })}
                        options={[
                          { value: 'solid',  label: t('apex_dash_solid') },
                          { value: 'dashed', label: t('apex_dash_dashed') },
                          { value: 'dotted', label: t('apex_dash_dotted') },
                        ]} />
                      {/* End caps - segmented control, each icon rendered with
                          its own stroke-linecap so it previews the actual result. */}
                      <label className="flex items-center gap-2">
                        <span className="text-[10px] uppercase flex-shrink-0" style={{ color: C.textDim, width: 54 }}>{t('apex_stroke_cap')}</span>
                        <div className="flex-1 flex gap-0.5 p-0.5 rounded" style={{ background: '#2c2c2c' }}>
                          {(['butt', 'round', 'square'] as const).map(cp => {
                            const on = (selectedEl.stroke!.cap ?? 'butt') === cp
                            return (
                              <button key={cp} title={t(`apex_cap_${cp}` as 'apex_cap_butt')}
                                onClick={() => updateSelected({ stroke: { ...selectedEl.stroke!, cap: cp } })}
                                className="flex-1 h-7 rounded flex items-center justify-center transition-colors"
                                style={{ background: on ? C.accent : 'transparent', color: on ? '#fff' : C.textDim }}>
                                <CapIcon cap={cp} />
                              </button>
                            )
                          })}
                        </div>
                      </label>
                      {/* Jointures (join) - segmented control; each chevron icon uses
                          its own stroke-linejoin (miter/round/bevel = its real shape). */}
                      <label className="flex items-center gap-2">
                        <span className="text-[10px] uppercase flex-shrink-0" style={{ color: C.textDim, width: 54 }}>{t('apex_stroke_join')}</span>
                        <div className="flex-1 flex gap-0.5 p-0.5 rounded" style={{ background: '#2c2c2c' }}>
                          {(['miter', 'round', 'bevel'] as const).map(jn => {
                            const on = (selectedEl.stroke!.join ?? 'miter') === jn
                            return (
                              <button key={jn} title={t(`apex_join_${jn}` as 'apex_join_miter')}
                                onClick={() => updateSelected({ stroke: { ...selectedEl.stroke!, join: jn } })}
                                className="flex-1 h-7 rounded flex items-center justify-center transition-colors"
                                style={{ background: on ? C.accent : 'transparent', color: on ? '#fff' : C.textDim }}>
                                <JoinIcon join={jn} />
                              </button>
                            )
                          })}
                        </div>
                      </label>
                      {/* Miter limit - only relevant for a miter join (past this
                          ratio the point is cut to a bevel). */}
                      {(selectedEl.stroke!.join ?? 'miter') === 'miter' && (
                        <label className="flex items-center gap-2">
                          <span className="text-[10px] uppercase flex-shrink-0" style={{ color: C.textDim, width: 54 }}>{t('apex_miter_limit')}</span>
                          <RangeSlider
                            min={1} max={50} step={0.5} className="flex-1"
                            accent={C.accent} trackColor="rgba(255,255,255,0.15)"
                            value={selectedEl.stroke!.miterLimit ?? 10}
                            onChange={v => updateSelected({ stroke: { ...selectedEl.stroke!, miterLimit: v } })}
                            aria-label={t('apex_miter_limit')}
                          />
                          <input
                            type="number" min={1} max={100} step={0.5}
                            value={selectedEl.stroke!.miterLimit ?? 10}
                            onChange={e => updateSelected({ stroke: { ...selectedEl.stroke!, miterLimit: Math.max(1, Math.min(100, Number(e.target.value))) } })}
                            className="w-14 px-1.5 py-0.5 rounded text-[11px] outline-none"
                            style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                          />
                        </label>
                      )}
                    </>
                  )}
                </div>
              </PropSection>

              {selectedEl.type === 'rect' && (() => {
                const re = selectedEl as import('../../../api').RectElement
                const corners = re.corners
                return (
                  <PropSection title={t('apex_rectangle')}>
                    <div className="px-2 pb-2 flex flex-col gap-2">
                      {!corners && (
                        <label className="flex flex-col gap-0.5">
                          <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_corner_radius')}</span>
                          <input
                            type="number" min={0}
                            value={re.cornerRadius}
                            onChange={e => updateSelected({ cornerRadius: Number(e.target.value) } as Partial<VectorElement>)}
                            className="w-full px-1.5 py-0.5 rounded text-[11px] outline-none"
                            style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                          />
                        </label>
                      )}
                      {/* Independent per-corner radii (TL / TR / BR / BL). */}
                      <div className="flex items-center gap-2">
                        <Checkbox variant="dark" checked={!!corners}
                          onChange={v => updateSelected((v
                            ? { corners: [re.cornerRadius, re.cornerRadius, re.cornerRadius, re.cornerRadius] }
                            : { corners: undefined, cornerRadius: corners ? Math.max(...corners) : re.cornerRadius }) as Partial<VectorElement>)} />
                        <span className="text-[11px]" style={{ color: C.text }}>{t('apex_rect_corners')}</span>
                      </div>
                      {corners && (
                        <div className="grid grid-cols-2 gap-1">
                          {([['apex_corner_tl', 0], ['apex_corner_tr', 1], ['apex_corner_bl', 3], ['apex_corner_br', 2]] as [string, number][]).map(([key, idx]) => (
                            <label key={key} className="flex flex-col gap-0.5">
                              <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t(key)}</span>
                              <input
                                type="number" min={0}
                                value={Math.round(corners[idx])}
                                onChange={e => {
                                  const next = [...corners] as [number, number, number, number]
                                  next[idx] = Math.max(0, Number(e.target.value))
                                  updateSelected({ corners: next } as Partial<VectorElement>)
                                }}
                                className="w-full px-1.5 py-0.5 rounded text-[11px] outline-none"
                                style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                              />
                            </label>
                          ))}
                        </div>
                      )}
                    </div>
                  </PropSection>
                )
              })()}

              {/* Parametric-shape params (polygon sides, star points/inner, gear teeth…)
                  now live in the contextual options bar (barShapeParams). */}

              {selectedEl.type === 'text' && (
                <PropSection title={t('apex_tool_text')}>
                  <div className="px-2 pb-2 flex flex-col gap-2">
                    <textarea
                      value={(selectedEl as TextElement).text}
                      onChange={e => updateText({ text: e.target.value })}
                      rows={2}
                      className="w-full px-1.5 py-1 rounded text-[11px] outline-none resize-y"
                      style={{ background: '#2c2c2c', border: `1px solid ${C.border}`, color: C.text }}
                    />
                    <FontSizeField theme="dark" height={26} fontSize={11} fontWidth={132} sizeWidth={60}
                      font={(selectedEl as TextElement).fontFamily} onFontChange={v => updateText({ fontFamily: v })}
                      fonts={['Inter', 'Georgia', 'Courier New', 'Arial', 'Times New Roman']}
                      size={String((selectedEl as TextElement).fontSize)} onSizeChange={v => updateText({ fontSize: Number(v) })}
                      sizes={[8, 10, 12, 14, 18, 24, 36, 48, 72, 144]} minSize={4} maxSize={400} />
                    <label className="flex flex-col gap-0.5">
                      <span className="text-[10px] uppercase" style={{ color: C.textDim }}>{t('apex_text_weight')}</span>
                      <Dropdown variant="dark" fontSize={11}
                        value={String((selectedEl as TextElement).fontWeight)}
                        onChange={v => updateText({ fontWeight: Number(v) })}
                        options={[
                          { value: '300', label: t('apex_text_light') },
                          { value: '400', label: t('apex_text_regular') },
                          { value: '700', label: t('apex_text_bold') },
                        ]} />
                    </label>
                    <div className="flex items-center gap-1">
                      {(['left','center','right'] as const).map(a => (
                        <button key={a} onClick={() => updateText({ align: a })}
                          className="flex-1 flex items-center justify-center h-6 rounded"
                          style={{ background: (selectedEl as TextElement).align === a ? C.accent + '30' : '#2a2a2a',
                                   color: (selectedEl as TextElement).align === a ? C.accent : C.textDim }}>
                          {a === 'left' ? <AlignLeft size={13} /> : a === 'center' ? <AlignCenter size={13} /> : <AlignRight size={13} />}
                        </button>
                      ))}
                      <button onClick={() => updateText({ italic: !(selectedEl as TextElement).italic })}
                        className="flex-1 flex items-center justify-center h-6 rounded italic text-xs"
                        style={{ background: (selectedEl as TextElement).italic ? C.accent + '30' : '#2a2a2a',
                                 color: (selectedEl as TextElement).italic ? C.accent : C.textDim }}>I</button>
                    </div>
                  </div>
                </PropSection>
              )}

              {alignSection}
              {arrangeSection}
              {selectedEl.type !== 'path' && selectedEl.type !== 'text' && (
                <div className="px-2 pt-1 pb-1">
                  <button onClick={convertToPath} className="flex items-center gap-2 w-full px-2 py-1.5 rounded text-[11px] transition-colors"
                    style={{ color: C.text, background: '#2a2a2a' }}>
                    <Waypoints size={12} /> {t('apex_convert_to_path')}
                  </button>
                </div>
              )}
              {deleteSection}
            </>
          ) : selectedIds.length >= 2 ? (
            <>
              <div className="px-3 py-2 text-[11px] font-medium" style={{ color: C.text }}>
                {t('apex_n_selected', { count: selectedIds.length })}
              </div>
              {alignSection}
              {distributeSection}
              {arrangeSection}
              {deleteSection}
            </>
          ) : (
            <div className="flex-1 flex items-center justify-center p-4">
              <p className="text-[11px] text-center" style={{ color: C.textDim }}>
                {tool === 'pen'
                  ? t('apex_pen_hint')
                  : tool === 'node'
                  ? t('apex_node_hint')
                  : t('apex_select_hint')}
              </p>
            </div>
          )}</>
    ) },
  }
  return {
    apexPanels,
  }
}
