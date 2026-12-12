import { useEffect, useRef, useState } from 'react'
import type { TFunction } from 'i18next'
import { Square, Circle, Type, ChevronRight, Eye, EyeOff, Lock, Unlock, Plus, Trash2, SlidersHorizontal, Layers, Contrast, Move, Copy, Search, FolderClosed, FolderOpen, GripVertical, CornerDownRight, Grid2x2, Image as ImageIcon, Link2, Sparkle, SquareDot } from 'lucide-react'
import { Dropdown, Toggle, MenuDropdown } from '@ui'
import { type LayerStructureItem } from '../../api'
import { C, Navigator, OptNum, useContextMenu, type CtxItem } from '../../ui'
import { BLEND_KEYS, blendLabel } from '../model/blend'
import { LAYER_COLORS } from '../model/constants'
import { findInTree, leaves, allNodes } from '../model/tree'
import { displayLayerName } from '../model/naming'
import { ADJUSTMENT_DEFS, type AdjustmentKind } from '../model/adjustmentLayers'
import { type Filter } from '../imaging/filters'
import type { LayerKindFilter } from './types'

// ── Layers panel ──────────────────────────────────────────────────────────────
// MenuItem/MenuBar/Navigator/OptNum live in ui/ (imported above).

// Live layer thumbnail: redraws the layer's real pixels whenever `version` bumps
// (driven by texture writes / structural changes - no polling). Raster only;
// other kinds use a glyph supplied by the parent.
export function LayerThumb({ paint, id, version }: { paint: (c: HTMLCanvasElement, id: string) => void; id: string; version: number }) {
  const ref = useRef<HTMLCanvasElement>(null)
  // Debounced repaint: preview sliders (adjustments/filters) bump `version` many
  // times per second; the GPU readback only runs once the burst settles.
  useEffect(() => {
    const c = ref.current; if (!c) return
    const handle = setTimeout(() => paint(c, id), 150)
    return () => clearTimeout(handle)
  }, [version, id, paint])
  return <canvas ref={ref} width={44} height={32}
                 style={{ width:34, height:25, imageRendering:'auto', display:'block' }} />
}

// Glyph thumbnail for non-raster kinds (text, adjustment, group).
export function KindThumb({ kind }: { kind: string }) {
  const Icon = kind === 'text' ? Type : kind === 'adjustment' ? SlidersHorizontal : kind === 'group' ? FolderClosed : Layers
  return (
    <div className="flex items-center justify-center"
         style={{ width:34, height:25, background:'#2a2a2a', border:'1px solid #3a3a3a' }}>
      <Icon size={13} style={{ color:'#9a9a9a' }} />
    </div>
  )
}

export function LayersPanel({
  t,
  layers, activeId, editLayerId, editName,
  onSelect, onToggleVisible, onToggleLock, onDelete, onAdd,
  onOpacity, onBlend, onStartRename, onCommitRename, onCancelRename,
  editingMask, onAddMask, onRemoveMask, onToggleEditMask,
  onDuplicate, onReorder, paintThumb, thumbVersion,
  onFill, onToggleLockAlpha, onToggleLockPosition, onGroup, onUngroup, onToggleClip, onToggleExpand,
  onMergeDown, canMergeDown, onFlatten, onSolo, onSetColor, onAddAdjustment, bare,
}: {
  t: TFunction
  layers: LayerStructureItem[]
  activeId: string | null
  editLayerId: string | null
  editName: string
  onSelect: (id: string) => void
  onToggleVisible: (id: string) => void
  onToggleLock: (id: string) => void
  onDelete: (id: string) => void
  onAdd: () => void
  onOpacity: (id: string, v: number) => void
  onBlend: (id: string, v: string) => void
  onStartRename: (id: string, name: string) => void
  onCommitRename: (name: string) => void
  onCancelRename: () => void
  editingMask: boolean
  onAddMask: (id: string) => void
  onRemoveMask: (id: string) => void
  onToggleEditMask: (id: string) => void
  onDuplicate: (id: string) => void
  onReorder: (dragId: string, targetId: string, after: boolean, intoGroup?: boolean) => void
  paintThumb: (c: HTMLCanvasElement, id: string) => void
  thumbVersion: number
  onFill: (id: string, v: number) => void
  onToggleLockAlpha: (id: string) => void
  onToggleLockPosition: (id: string) => void
  onGroup: (id: string) => void
  onUngroup: (id: string) => void
  onToggleClip: (id: string) => void
  onToggleExpand: (id: string) => void
  onMergeDown: (id: string) => void
  canMergeDown: (id: string) => boolean
  onFlatten: () => void
  onSolo: (id: string) => void
  onSetColor: (id: string, color: string | undefined) => void
  onAddAdjustment: (kind: AdjustmentKind) => void
  bare?: boolean
}) {
  const C2 = C
  const [open, setOpen] = useState(true)
  const isOpen = bare || open
  const [filter, setFilter] = useState('')
  // Photoshop's filter row: a set of kind toggles plus a master switch that turns
  // the whole thing off without losing what was selected.
  const [kinds, setKinds] = useState<Set<LayerKindFilter>>(() => new Set())
  const [filterOn, setFilterOn] = useState(true)
  const adjBtnRef = useRef<HTMLSpanElement>(null)
  const [adjMenu, setAdjMenu] = useState<{ top: number; left: number } | null>(null)
  const toggleKind = (k: LayerKindFilter) => setKinds(prev => {
    const next = new Set(prev)
    if (next.has(k)) next.delete(k); else next.add(k)
    return next
  })
  // Drag-and-drop reorder. dragIdRef is synchronous (drag events fire faster
  // than React commits state); dragId/drop states drive only the visuals.
  const dragIdRef = useRef<string | null>(null)
  const [dragId, setDragId] = useState<string | null>(null)
  const [drop, setDrop] = useState<{ id: string; mode: 'before'|'after'|'into' } | null>(null)
  const clearDrag = () => { dragIdRef.current = null; setDragId(null); setDrop(null) }

  const q = filter.trim().toLowerCase()
  const isBg = (l: LayerStructureItem) => l.name === 'Fond'
  const leafCount = leaves(layers).length
  const active = findInTree(layers, activeId)
  const ctx = useContextMenu()

  // Floating right-click menu for a layer/group row.
  const openRowMenu = (e: React.MouseEvent, layer: LayerStructureItem) => {
    onSelect(layer.id)
    const isGroup = !!layer.children
    const items: CtxItem[] = [
      { label: t('layer_duplicate'), onClick: () => onDuplicate(layer.id), shortcut: 'Ctrl+J' },
      { label: t('layer_rename'),    onClick: () => onStartRename(layer.id, layer.name) },
      'sep',
      { label: layer.visible ? t('layer_hide') : t('layer_show'), onClick: () => onToggleVisible(layer.id) },
      { label: t('layer_solo'), onClick: () => onSolo(layer.id) },
      { label: layer.locked ? t('layer_unlock_all') : t('layer_lock_all'), onClick: () => onToggleLock(layer.id) },
      'sep',
      isGroup
        ? { label: t('layer_ungroup'), onClick: () => onUngroup(layer.id), shortcut: 'Ctrl+Shift+G' }
        : { label: t('layer_group'),   onClick: () => onGroup(layer.id), shortcut: 'Ctrl+G' },
      ...(!isGroup ? [{ label: t('layer_merge_down'), onClick: () => onMergeDown(layer.id), disabled: !canMergeDown(layer.id), shortcut: 'Ctrl+E' } as CtxItem] : []),
      { label: t('layer_flatten'), onClick: onFlatten, shortcut: 'Ctrl+Shift+E' },
      ...(!isGroup ? [(layer.mask?.enabled
        ? { label: t('layer_mask_remove'), onClick: () => onRemoveMask(layer.id) }
        : { label: t('layer_mask_add'),    onClick: () => onAddMask(layer.id) }) as CtxItem] : []),
      ...(!isGroup ? [{ label: t('layer_clip'), onClick: () => onToggleClip(layer.id) } as CtxItem] : []),
      'sep',
      // Colour tags.
      ...LAYER_COLORS.map(c => ({
        label: `${c.dot} ${t(c.key)}`, onClick: () => onSetColor(layer.id, c.value),
      } as CtxItem)),
      { label: t('layer_color_none'), onClick: () => onSetColor(layer.id, undefined), disabled: !layer.colorLabel },
      'sep',
      { label: t('layer_delete'), onClick: () => onDelete(layer.id), danger: true, disabled: leafCount <= 1, shortcut: 'Suppr' },
    ]
    ctx.open(e, items)
  }

  // One layer/group row (recursive for groups).
  const renderNode = (layer: LayerStructureItem, depth: number): React.ReactNode => {
    const isActive = layer.id === activeId
    const isEditing = layer.id === editLayerId
    const bg = isBg(layer)
    const isGroup = !!layer.children
    const dropHere = drop?.id === layer.id ? drop.mode : null
    const indent = 4 + depth * 13
    const row = (
      <div key={layer.id}
           draggable={!bg && !q}
           onDragStart={e => { dragIdRef.current = layer.id; setDragId(layer.id)
             e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', layer.id); e.stopPropagation() }}
           onDragOver={e => { const dg = dragIdRef.current; if (!dg || dg === layer.id) return; e.preventDefault()
             const r = e.currentTarget.getBoundingClientRect(); const f = (e.clientY - r.top) / r.height
             const mode = isGroup && f > 0.3 && f < 0.7 ? 'into' : f > 0.5 ? 'after' : 'before'
             setDrop({ id: layer.id, mode }) }}
           onDragLeave={() => setDrop(d => d?.id === layer.id ? null : d)}
           onDrop={e => { e.preventDefault(); e.stopPropagation()
             const dg = e.dataTransfer.getData('text/plain') || dragIdRef.current
             if (dg && dg !== layer.id) {
               const r = e.currentTarget.getBoundingClientRect(); const f = (e.clientY - r.top) / r.height
               const mode = isGroup && f > 0.3 && f < 0.7 ? 'into' : f > 0.5 ? 'after' : 'before'
               onReorder(dg, layer.id, mode === 'after', mode === 'into')
             }
             clearDrag() }}
           onDragEnd={clearDrag}
           onClick={() => onSelect(layer.id)}
           onContextMenu={e => openRowMenu(e, layer)}
           className="cursor-pointer group relative"
           style={{ borderBottom:`1px solid ${C2.border}`,
                    borderTop: dropHere === 'before' ? `2px solid ${C2.accent}` : '2px solid transparent',
                    boxShadow: dropHere === 'after' ? `inset 0 -2px 0 ${C2.accent}` : undefined,
                    background: dropHere === 'into' ? C2.accent+'33' : isActive ? C2.accent+'18' : isGroup ? '#ffffff08' : 'transparent' }}>
        {/* Colour tag strip (right edge) */}
        {layer.colorLabel && <div className="absolute right-0 top-0 bottom-0 pointer-events-none" style={{ width: 3, background: layer.colorLabel }} />}
        {/* Row 1 */}
        <div className="flex items-center gap-1 pr-2 pt-1.5 pb-0.5" style={{ paddingLeft: indent, opacity: dragId === layer.id ? 0.4 : 1 }}>
          <GripVertical size={11} className="opacity-0 group-hover:opacity-40 flex-shrink-0" style={{ color:C2.textDim, cursor:'grab' }} />
          <button onClick={e=>{e.stopPropagation(); e.altKey ? onSolo(layer.id) : onToggleVisible(layer.id)}}
                  title={t('layer_solo_hint')} className="flex-shrink-0">
            {layer.visible ? <Eye size={11} style={{ color:C2.textDim }} /> : <EyeOff size={11} style={{ color:'#555' }} />}
          </button>
          {isGroup ? (
            <>
              <button onClick={e=>{e.stopPropagation();onToggleExpand(layer.id)}} className="flex-shrink-0">
                <ChevronRight size={12} style={{ color:C2.textDim, transform: layer.expanded ? 'rotate(90deg)' : undefined, transition:'transform .1s' }} />
              </button>
              {layer.expanded ? <FolderOpen size={14} className="flex-shrink-0" style={{ color:'#d4a85a' }} />
                              : <FolderClosed size={14} className="flex-shrink-0" style={{ color:'#d4a85a' }} />}
            </>
          ) : (
            <>
              {layer.clipping && <CornerDownRight size={11} className="flex-shrink-0" style={{ color:C2.accent }} />}
              <div className="flex-shrink-0 overflow-hidden border" style={{ borderColor: isActive ? C2.accent : '#3a3a3a' }}>
                {layer.type === 'raster' || !layer.type
                  ? <LayerThumb paint={paintThumb} id={layer.id} version={thumbVersion} />
                  : <KindThumb kind={layer.type} />}
              </div>
              {layer.mask?.enabled && (
                <button onClick={e=>{e.stopPropagation(); onSelect(layer.id); onToggleEditMask(layer.id)}}
                        title={t('layer_mask_edit')} className="flex-shrink-0 rounded flex items-center justify-center"
                        style={{ width:25, height:25, background:'#fff', border:`2px solid ${isActive && editingMask ? C2.accent : '#777'}` }}>
                  <Circle size={9} style={{ color:'#111' }} />
                </button>
              )}
            </>
          )}
          {isEditing ? (
            <input autoFocus value={editName}
                   onChange={e => onStartRename(layer.id, e.target.value)}
                   onBlur={() => onCommitRename(editName)}
                   onKeyDown={e => { if (e.key==='Enter') onCommitRename(editName); if (e.key==='Escape') onCancelRename(); e.stopPropagation() }}
                   onClick={e => e.stopPropagation()}
                   className="flex-1 text-[11px] px-1 py-0 rounded outline-none"
                   style={{ background:'#111', color:C2.text, border:`1px solid ${C2.accent}` }} />
          ) : (
            <span className="flex-1 truncate text-[11px]"
                  style={{ color:isActive?C2.accent:C2.text, fontStyle: bg ? 'italic' : undefined, fontWeight: isGroup ? 600 : 400 }}
                  onDoubleClick={e => { if (bg) return; e.stopPropagation(); onStartRename(layer.id, layer.name) }}>
              {displayLayerName(t, layer.name)}
            </span>
          )}
          {bg ? <Lock size={10} className="flex-shrink-0" style={{ color:'#777' }} /> : (
            <div className="flex items-center gap-0.5 opacity-0 group-hover:opacity-100">
              {!isGroup && (layer.mask?.enabled
                ? <button onClick={e=>{e.stopPropagation();onRemoveMask(layer.id)}} title={t('layer_mask_remove')}><Square size={10} style={{ color:'#e0a84a' }} /></button>
                : <button onClick={e=>{e.stopPropagation();onAddMask(layer.id)}} title={t('layer_mask_add')}><Circle size={10} style={{ color:C2.textDim }} /></button>)}
              {!isGroup && depth === 0 && (
                <button onClick={e=>{e.stopPropagation();onToggleClip(layer.id)}} title={t(layer.clipping?'layer_unclip':'layer_clip')}>
                  <CornerDownRight size={10} style={{ color: layer.clipping ? C2.accent : C2.textDim }} />
                </button>
              )}
              {isGroup
                ? <button onClick={e=>{e.stopPropagation();onUngroup(layer.id)}} title={t('layer_ungroup')}><FolderOpen size={10} style={{ color:C2.textDim }} /></button>
                : <button onClick={e=>{e.stopPropagation();onGroup(layer.id)}} title={t('layer_group')}><FolderClosed size={10} style={{ color:C2.textDim }} /></button>}
              <button onClick={e=>{e.stopPropagation();onDuplicate(layer.id)}} title={t('layer_duplicate')}><Copy size={10} style={{ color:C2.textDim }} /></button>
              <button onClick={e=>{e.stopPropagation();onToggleLock(layer.id)}}>
                {layer.locked ? <Lock size={10} style={{ color:C2.accent }} /> : <Unlock size={10} style={{ color:C2.textDim }} />}
              </button>
              {leafCount > 1 && <button onClick={e=>{e.stopPropagation();onDelete(layer.id)}}><Trash2 size={10} style={{ color:'#e84a4a' }} /></button>}
            </div>
          )}
        </div>
        {/* Blend mode, opacity and fill are NOT repeated per row: like Photoshop
            they live in the panel header and act on the selected layer, which
            keeps every row a single compact line. */}
      </div>
    )
    if (isGroup && layer.expanded && !q) {
      return <div key={layer.id}>{row}{layer.children!.map(c => renderNode(c, depth + 1))}</div>
    }
    return row
  }

  // Filtering flattens the tree, exactly as Photoshop does while a filter is on.
  const kindOf = (l: LayerStructureItem): LayerKindFilter =>
    l.children ? 'group' : l.type === 'adjustment' ? 'adjustment' : l.type === 'text' ? 'text' : 'raster'
  const filterActive = filterOn && (!!q || kinds.size > 0)
  const flat = filterActive
    ? allNodes(layers).filter(l =>
        (!q || displayLayerName(t, l.name).toLowerCase().includes(q))
        && (kinds.size === 0 || kinds.has(kindOf(l))))
    : null

  const LockBtn = ({ on, title, children, onClick }: { on?: boolean; title: string; children: React.ReactNode; onClick: () => void }) => (
    <button onClick={onClick} title={title} disabled={!active}
            className="p-1 rounded disabled:opacity-30"
            style={{ background: on ? C2.accent+'33' : 'transparent', border:`1px solid ${on ? C2.accent : 'transparent'}` }}>
      {children}
    </button>
  )

  const KindBtn = ({ on, title, children, onClick, disabled }: { on?: boolean; title: string; children: React.ReactNode; onClick: () => void; disabled?: boolean }) => (
    <button onClick={onClick} title={title} disabled={disabled} aria-pressed={!!on}
            className="p-1 rounded disabled:opacity-30"
            style={{ background: on ? C2.accent+'33' : 'transparent', border:`1px solid ${on ? C2.accent : 'transparent'}` }}>
      {children}
    </button>
  )

  /** Bottom action bar button; `todo` marks a slot whose feature is not wired yet. */
  const ActBtn = ({ title, onClick, children, disabled, todo }: { title: string; onClick?: () => void; children: React.ReactNode; disabled?: boolean; todo?: boolean }) => (
    <button onClick={onClick} title={todo ? `${title} - ${t('layer_soon')}` : title} disabled={disabled || todo}
            className="p-1 rounded hover:bg-white/10 disabled:opacity-25">
      {children}
    </button>
  )

  return (
    <div className="flex flex-col flex-1 min-h-0" style={{ borderBottom:`1px solid ${C2.border}` }}>
      {!bare && (
      <div className="flex items-center px-2 flex-shrink-0" style={{ height:28, background:C2.toolbar, borderBottom:`1px solid ${C2.border}` }}>
        <button onClick={() => setOpen(v=>!v)} className="flex items-center gap-1.5 flex-1">
          <Layers size={11} style={{ color:C2.textDim }} />
          <span className="text-[11px] font-medium" style={{ color:'#c0c0c0' }}>{t('layer_panel_layers')}</span>
          <ChevronRight size={10} style={{ color:C2.textDim, transform:open?'rotate(90deg)':undefined, transition:'transform .1s' }} />
        </button>
        <button onClick={onAdd} title={t('layer_new_layer')} className="p-0.5 rounded hover:bg-white/10"><Plus size={11} style={{ color:C2.textDim }} /></button>
      </div>
      )}

      {/* Filter row: search by name + kind toggles + master switch. */}
      {isOpen && (
        <div className="flex items-center gap-1 px-2 flex-shrink-0 overflow-hidden" style={{ height:28, background:C2.toolbar, borderBottom:`1px solid ${C2.border}`, opacity: filterOn ? 1 : 0.45 }}>
          <div className="flex items-center gap-1 rounded px-1.5 min-w-0 flex-1"
               style={{ height:20, border:`1px solid ${C2.border}`, background:'#2b2b2b' }}>
            <Search size={10} style={{ color:C2.textDim }} />
            <input value={filter} onChange={e => setFilter(e.target.value)} placeholder={t('layer_filter_placeholder')}
                   disabled={!filterOn}
                   className="w-full text-[11px] bg-transparent outline-none" style={{ color:C2.text }} />
          </div>
          <div className="flex items-center gap-0.5 flex-shrink-0">
            <KindBtn on={kinds.has('raster')}     title={t('layer_kind_raster')}     onClick={() => toggleKind('raster')}     disabled={!filterOn}><ImageIcon size={12} style={{ color:C2.text }} /></KindBtn>
            <KindBtn on={kinds.has('adjustment')} title={t('layer_kind_adjustment')} onClick={() => toggleKind('adjustment')} disabled={!filterOn}><Contrast size={12} style={{ color:C2.text }} /></KindBtn>
            <KindBtn on={kinds.has('text')}       title={t('layer_kind_text')}       onClick={() => toggleKind('text')}       disabled={!filterOn}><Type size={12} style={{ color:C2.text }} /></KindBtn>
            <KindBtn on={kinds.has('group')}      title={t('layer_kind_group')}      onClick={() => toggleKind('group')}      disabled={!filterOn}><FolderClosed size={12} style={{ color:C2.text }} /></KindBtn>
          </div>
          {/* Master switch - keeps the chosen kinds while showing everything. */}
          <span className="ml-1 flex-shrink-0" title={t('layer_filter_toggle')}>
            <Toggle size="sm" checked={filterOn} onChange={e => setFilterOn(e.target.checked)}
                    aria-label={t('layer_filter_toggle')} />
          </span>
        </div>
      )}

      {/* Blend mode + opacity of the active layer. */}
      {isOpen && (
        <div className="flex items-center gap-1 px-2 flex-shrink-0" style={{ height:26, background:C2.toolbar, borderBottom:`1px solid ${C2.border}` }}>
          <Dropdown variant="dark" className="flex-1 min-w-0" fontSize={11} height={20}
                    value={active?.blendMode ?? 'normal'} disabled={!active}
                    onChange={v => active && onBlend(active.id, v)}
                    options={BLEND_KEYS.map(k => ({ value: k, label: blendLabel(t, k) }))} />
          <OptNum label={t('layer_opacity_label')} value={active?.opacity ?? 100} min={0} max={100} suffix="%"
                  onChange={v => active && onOpacity(active.id, v)} disabled={!active} C={C2} />
        </div>
      )}

      {/* Locks + fill opacity, mirroring Photoshop's "Verrou / Fond" row. */}
      {isOpen && (
        <div className="flex items-center gap-1 px-2 flex-shrink-0" style={{ height:26, background:C2.toolbar, borderBottom:`1px solid ${C2.border}` }}>
          <span className="text-[10px] mr-0.5 flex-shrink-0" style={{ color:C2.textDim }}>{t('layer_lock_label')}</span>
          <LockBtn on={!!active?.lockAlpha} title={t('layer_lock_alpha')} onClick={() => active && onToggleLockAlpha(active.id)}><Grid2x2 size={11} style={{ color:C2.text }} /></LockBtn>
          <LockBtn on={!!active?.lockPosition} title={t('layer_lock_position')} onClick={() => active && onToggleLockPosition(active.id)}><Move size={11} style={{ color:C2.text }} /></LockBtn>
          <LockBtn on={!!active?.locked} title={t('layer_lock_all')} onClick={() => active && onToggleLock(active.id)}><Lock size={11} style={{ color:C2.text }} /></LockBtn>
          <div className="ml-auto flex-shrink-0">
            <OptNum label={t('layer_fill_label')} value={active?.fill ?? 100} min={0} max={100} suffix="%"
                    onChange={v => active && onFill(active.id, v)} disabled={!active} C={C2} />
          </div>
        </div>
      )}

      {isOpen && (
        <div className="overflow-y-auto flex-1">
          {flat ? flat.map(l => renderNode(l, 0)) : layers.map(l => renderNode(l, 0))}
        </div>
      )}

      {/* Action bar, in Photoshop's order: link · fx · mask · adjustment ·
          group · new · delete. Slots whose feature is not implemented yet are
          present but disabled, so the bar does not silently change shape later. */}
      {isOpen && (
        <div className="flex items-center justify-center gap-1 px-2 flex-shrink-0" style={{ height:28, background:C2.toolbar, borderTop:`1px solid ${C2.border}` }}>
          <ActBtn title={t('layer_link')} todo><Link2 size={13} style={{ color:C2.textDim }} /></ActBtn>
          <ActBtn title={t('layer_effects')} todo><Sparkle size={13} style={{ color:C2.textDim }} /></ActBtn>
          <ActBtn title={active?.mask?.enabled ? t('layer_mask_remove') : t('layer_mask_add')}
                  disabled={!active || !!active.children}
                  onClick={() => active && !active.children && (active.mask?.enabled ? onRemoveMask(active.id) : onAddMask(active.id))}>
            <SquareDot size={13} style={{ color:C2.textDim }} />
          </ActBtn>
          <ActBtn title={t('layer_adjustment_new')}
                  onClick={() => {
                    const r = adjBtnRef.current?.getBoundingClientRect()
                    setAdjMenu(r ? { top: r.top, left: r.right + 4 } : null)
                  }}>
            <span ref={adjBtnRef}><Contrast size={13} style={{ color:C2.textDim }} /></span>
          </ActBtn>
          <ActBtn title={t(active?.children ? 'layer_ungroup' : 'layer_group')} disabled={!active}
                  onClick={() => active && (active.children ? onUngroup(active.id) : onGroup(active.id))}>
            {active?.children ? <FolderOpen size={13} style={{ color:C2.textDim }} /> : <FolderClosed size={13} style={{ color:C2.textDim }} />}
          </ActBtn>
          <ActBtn title={t('layer_duplicate')} disabled={!activeId} onClick={() => activeId && onDuplicate(activeId)}>
            <Copy size={13} style={{ color:C2.textDim }} />
          </ActBtn>
          <ActBtn title={t('layer_new_layer')} onClick={onAdd}><Plus size={14} style={{ color:C2.textDim }} /></ActBtn>
          <ActBtn title={t('layer_delete')} disabled={leafCount<=1 || !activeId} onClick={() => activeId && onDelete(activeId)}>
            <Trash2 size={13} style={{ color:C2.textDim }} />
          </ActBtn>
        </div>
      )}
      {ctx.menu}
      {/* Adjustment-layer menu, grouped exactly like Photoshop's: fill layers,
          tonal, colour, then the mapping operators. Entries the compositor
          cannot render yet are listed but disabled. */}
      {adjMenu && (
        <MenuDropdown
          theme="dark"
          pos={{ top: adjMenu.top, left: adjMenu.left, minWidth: 230 }}
          onClose={() => setAdjMenu(null)}
          items={ADJUSTMENT_DEFS.flatMap((d, i, arr) => {
            const sep = i > 0 && arr[i - 1].group !== d.group
            const item = {
              type: 'action' as const,
              label: t(d.labelKey),
              disabled: !d.implemented,
              onClick: () => { onAddAdjustment(d.kind); setAdjMenu(null) },
            }
            return sep ? [{ type: 'separator' as const }, item] : [item]
          })}
        />
      )}
    </div>
  )
}

