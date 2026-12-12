import { type VectorElement, type VectorPageData } from '../../api'
import { C as SHELL_C } from '../../ui'
import { useState, useRef, useEffect } from 'react'
import { ChevronRight, AlignLeft, AlignCenter, AlignRight, AlignStartVertical, AlignCenterVertical, AlignEndVertical, AlignHorizontalDistributeCenter, AlignVerticalDistributeCenter, FlipHorizontal, FlipVertical, RotateCw, BringToFront, SendToBack, Group, Ungroup, Copy, Folder, FolderOpen, GripVertical, Eye, EyeOff, Lock, Unlock } from 'lucide-react'
import { RangeSlider } from '@ui'
import { type TFunction } from 'i18next'
import { BoolOp } from './pathOps'
import { AnchorType } from './pathEdit'
import { C, Tool } from './common'
import { elBBox } from './geometry'
import { paintElement } from './render'

// ── Helpers ────────────────────────────────────────────────────────────────────

export function updateEl(
  id: string,
  patch: Partial<VectorElement>,
  setter: React.Dispatch<React.SetStateAction<VectorPageData>>,
) {
  setter(prev => ({
    ...prev,
    elements: prev.elements.map(el => el.id === id ? { ...el, ...patch } as VectorElement : el),
  }))
}

// Illustrator-style boolean-op glyphs: two overlapping rounded squares, the
// resulting region shown filled in the module accent.
export function PathfinderGlyph({ op }: { op: BoolOp }) {
  const A = '#888', B = SHELL_C.accent
  const r1 = { x: 2, y: 3, w: 9, h: 9 }
  const r2 = { x: 7, y: 6, w: 9, h: 9 }
  const rect = (r: { x:number;y:number;w:number;h:number }, fill: string, stroke = 'none', op2 = 1) =>
    <rect x={r.x} y={r.y} width={r.w} height={r.h} rx={1.5} fill={fill} stroke={stroke} strokeWidth={1} opacity={op2} />
  return (
    <svg width={18} height={18} viewBox="0 0 18 18">
      {op === 'union' && <>{rect(r1, B)}{rect(r2, B)}</>}
      {op === 'subtract' && <>{rect(r1, B)}{rect(r2, '#2a2a2a', A)}</>}
      {op === 'intersect' && <>
        <rect x={r1.x} y={r1.y} width={r1.w} height={r1.h} rx={1.5} fill="none" stroke={A} strokeWidth={1} />
        <rect x={r2.x} y={r2.y} width={r2.w} height={r2.h} rx={1.5} fill="none" stroke={A} strokeWidth={1} />
        <rect x={r2.x} y={r1.y} width={r1.x + r1.w - r2.x} height={r2.y + r2.h - r1.y} fill={B} />
      </>}
      {op === 'exclude' && <>{rect(r1, B, 'none', 0.55)}{rect(r2, B, 'none', 0.55)}
        <rect x={r2.x} y={r1.y} width={r1.x + r1.w - r2.x} height={r2.y + r2.h - r1.y} fill="#2a2a2a" />
      </>}
    </svg>
  )
}

export function PropSection({ title, children }: { title: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(true)
  return (
    <div style={{ borderBottom: `1px solid #2a2a2a` }}>
      <button
        onClick={() => setOpen(v => !v)}
        className="flex items-center justify-between w-full px-3 py-1.5"
        style={{ color: '#c0c0c0' }}
      >
        <span className="text-[11px] font-medium">{title}</span>
        <ChevronRight size={11} style={{ transform: open ? 'rotate(90deg)' : undefined, transition: 'transform 0.1s' }} />
      </button>
      {open && children}
    </div>
  )
}

// Tiny live thumbnail of an element, rendered with the real paint pipeline.
// Elements are immutable, so the effect only re-runs when the element changes.
// Distinct glyph per node type for the direct-selection contextual toolbar.
export function NodeTypeIcon({ type, size = 16 }: { type: AnchorType; size?: number }) {
  const common = { width: size, height: size, viewBox: '0 0 16 16', fill: 'none', stroke: 'currentColor', strokeWidth: 1.4, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const }
  if (type === 'sharp') return (
    <svg {...common}><path d="M2.5 13 L8 3.5 L13.5 13" /><rect x="6" y="1.6" width="4" height="4" rx="0.5" fill="currentColor" stroke="none" /></svg>
  )
  if (type === 'smooth') return (
    <svg {...common}><path d="M2 11.5 C 4.5 5, 11.5 5, 14 11.5" /><line x1="3.5" y1="6.6" x2="12.5" y2="6.6" strokeWidth="1" /><circle cx="8" cy="6.6" r="2.1" fill="currentColor" stroke="none" /></svg>
  )
  if (type === 'symmetric') return (
    <svg {...common}><path d="M2 11.5 C 4.5 5, 11.5 5, 14 11.5" /><line x1="2.5" y1="6.6" x2="13.5" y2="6.6" strokeWidth="1" /><circle cx="2.5" cy="6.6" r="1.3" fill="currentColor" stroke="none" /><circle cx="13.5" cy="6.6" r="1.3" fill="currentColor" stroke="none" /><circle cx="8" cy="6.6" r="2.1" fill="currentColor" stroke="none" /></svg>
  )
  // smart: flowing curve + auto handle bar (dashed), round node.
  return (
    <svg {...common}><path d="M2 12 C 5.5 12, 5 4, 8 4 C 11 4, 10.5 12, 14 12" /><circle cx="8" cy="4" r="2.1" fill="currentColor" stroke="none" /></svg>
  )
}

// Stroke-JOIN icon that literally demonstrates the join: a chevron drawn with the
// matching `stroke-linejoin`, so miter shows a sharp apex, round a curved one, bevel
// a cut one - exactly what the setting does to the artwork.
export function JoinIcon({ join, size = 17 }: { join: 'miter' | 'round' | 'bevel'; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth={3.4} strokeLinejoin={join} strokeLinecap="butt">
      <polyline points="3,14 9,5 15,14" />
    </svg>
  )
}
// Stroke-CAP icon: a thick stub whose ends render with the matching `stroke-linecap`.
export function CapIcon({ cap, size = 17 }: { cap: 'butt' | 'round' | 'square'; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth={5} strokeLinecap={cap}>
      <line x1="5" y1="9" x2="13" y2="9" />
    </svg>
  )
}

// Compact labelled slider used inside the contextual options bar.
export function BarSlider({ label, min, max, step = 1, value, onChange, fmt, width = 78 }: {
  label: string; min: number; max: number; step?: number; value: number
  onChange: (v: number) => void; fmt: (v: number) => string; width?: number
}) {
  return (
    <label className="flex items-center gap-1.5 flex-shrink-0" title={label}>
      <span className="text-[10px] uppercase whitespace-nowrap" style={{ color: C.textDim }}>{label}</span>
      <div style={{ width }}>
        <RangeSlider className="w-full" min={min} max={max} step={step} value={value} onChange={onChange}
          accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} />
      </div>
      <span className="text-[10px] w-8 text-right tabular-nums" style={{ color: C.text }}>{fmt(value)}</span>
    </label>
  )
}
// Compact text/icon button used inside the contextual options bar.
export function BarButton({ label, icon, onClick, title }: { label?: string; icon?: React.ReactNode; onClick: () => void; title: string }) {
  return (
    <button title={title} onClick={onClick}
      className="h-7 px-2 rounded flex items-center gap-1.5 text-[11px] transition-colors flex-shrink-0"
      style={{ background: C.toolbar, color: C.text }}
      onMouseEnter={e => { e.currentTarget.style.background = C.active }}
      onMouseLeave={e => { e.currentTarget.style.background = C.toolbar }}>
      {icon}{label && <span className="whitespace-nowrap">{label}</span>}
    </button>
  )
}

// Persistent Affinity-style options bar under the menu bar (full width, flush
// left). Shows tool-contextual controls (node-type conversions in direct-select,
// freehand settings, shape params, pathfinder, path ops) plus always-present
// default commands (align / distribute / flip / order / group).
export function ApexOptionsBar(props: {
  tool: Tool; selCount: number; nodeMode: boolean; nodeSelCount: number
  activeAnchorType: AnchorType | null; setAnchorType: (t: AnchorType) => void; toolLabel: string
  align: (m: 'left' | 'hcenter' | 'right' | 'top' | 'vcenter' | 'bottom') => void
  distribute: (a: 'h' | 'v') => void; flip: (a: 'h' | 'v') => void
  reorder: (m: 'front' | 'back' | 'forward' | 'backward') => void; rotate90: (d: 1 | -1) => void
  duplicateSel: () => void; groupSel: () => void; ungroupSel: () => void; t: TFunction
  context?: React.ReactNode
}) {
  const { nodeMode, nodeSelCount, activeAnchorType, setAnchorType, toolLabel, align, distribute, flip, reorder, rotate90, duplicateSel, groupSel, ungroupSel, t, context } = props
  const has = props.selCount >= 1, dist = props.selCount >= 3, grp = props.selCount >= 2
  const S = 15
  const iconBtn = (title: string, dis: boolean, cb: () => void, icon: React.ReactNode, flipX?: boolean) => (
    <button key={title} title={title} disabled={dis} onClick={cb}
      className="w-7 h-7 rounded flex items-center justify-center transition-colors flex-shrink-0"
      style={{ color: dis ? C.textDim : C.text, opacity: dis ? 0.4 : 1, cursor: dis ? 'default' : 'pointer', transform: flipX ? 'scaleX(-1)' : undefined }}
      onMouseEnter={e => { if (!dis) e.currentTarget.style.background = C.active }}
      onMouseLeave={e => { e.currentTarget.style.background = 'transparent' }}>
      {icon}
    </button>
  )
  const sep = (k: string) => <div key={k} className="w-px h-5 mx-1 flex-shrink-0" style={{ background: C.border }} />
  return (
    <div className="flex items-center gap-0.5 h-full px-2 overflow-x-auto" style={{ color: C.text }}>
      {nodeMode ? (
        <>
          <span className="text-[11px] font-medium mr-1 flex-shrink-0" style={{ color: C.textDim }}>
            {t('apex_node_type')}{nodeSelCount > 1 ? ` (${nodeSelCount})` : ''}
          </span>
          {([['sharp', t('apex_node_sharp')], ['smooth', t('apex_node_smooth')], ['symmetric', t('apex_node_symmetric')], ['smart', t('apex_node_smart')]] as [AnchorType, string][]).map(([type, label]) => {
            const active = activeAnchorType === type, off = nodeSelCount === 0
            return (
              <button key={type} title={off ? `${label} - ${t('apex_node_pick_hint')}` : label} disabled={off}
                onClick={() => setAnchorType(type)}
                className="h-7 px-2 rounded flex items-center gap-1.5 text-[11px] transition-colors flex-shrink-0"
                style={{ background: active ? C.accent : C.toolbar, color: active ? '#fff' : (off ? C.textDim : C.text), opacity: off ? 0.5 : 1, cursor: off ? 'default' : 'pointer' }}
                onMouseEnter={e => { if (!active && !off) e.currentTarget.style.background = C.active }}
                onMouseLeave={e => { if (!active && !off) e.currentTarget.style.background = C.toolbar }}>
                <NodeTypeIcon type={type} /><span>{label}</span>
              </button>
            )
          })}
        </>
      ) : (
        <span className="text-[11px] font-semibold mr-1 flex-shrink-0" style={{ color: C.textDim }}>{toolLabel}</span>
      )}
      {!nodeMode && context && <>{sep('sc')}{context}</>}
      {has && <>
        {sep('s0')}
        {iconBtn(t('apex_align_left'),     !has, () => align('left'),    <AlignLeft size={S} />)}
        {iconBtn(t('apex_align_center_h'), !has, () => align('hcenter'), <AlignCenter size={S} />)}
        {iconBtn(t('apex_align_right'),    !has, () => align('right'),   <AlignRight size={S} />)}
        {iconBtn(t('apex_align_top'),      !has, () => align('top'),     <AlignStartVertical size={S} />)}
        {iconBtn(t('apex_align_center_v'), !has, () => align('vcenter'), <AlignCenterVertical size={S} />)}
        {iconBtn(t('apex_align_bottom'),   !has, () => align('bottom'),  <AlignEndVertical size={S} />)}
        {sep('s1')}
        {iconBtn(t('apex_distribute_h'), !dist, () => distribute('h'), <AlignHorizontalDistributeCenter size={S} />)}
        {iconBtn(t('apex_distribute_v'), !dist, () => distribute('v'), <AlignVerticalDistributeCenter size={S} />)}
        {sep('s2')}
        {iconBtn(t('apex_flip_h'), !has, () => flip('h'), <FlipHorizontal size={S} />)}
        {iconBtn(t('apex_flip_v'), !has, () => flip('v'), <FlipVertical size={S} />)}
        {iconBtn(t('apex_rotate_ccw'), !has, () => rotate90(-1), <RotateCw size={S} />, true)}
        {iconBtn(t('apex_rotate_cw'),  !has, () => rotate90(1),  <RotateCw size={S} />)}
        {sep('s3')}
        {iconBtn(t('apex_bring_front'), !has, () => reorder('front'), <BringToFront size={S} />)}
        {iconBtn(t('apex_send_back'),   !has, () => reorder('back'),  <SendToBack size={S} />)}
        {sep('s4')}
        {iconBtn(t('apex_group'),     !grp, groupSel,     <Group size={S} />)}
        {iconBtn(t('apex_ungroup'),   !has, ungroupSel,   <Ungroup size={S} />)}
        {iconBtn(t('apex_duplicate'), !has, duplicateSel, <Copy size={S} />)}
      </>}
    </div>
  )
}

export function ElementThumb({ el }: { el: VectorElement }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const cv = ref.current
    if (!cv) return
    const c2d = cv.getContext('2d')
    if (!c2d) return
    const dpr = window.devicePixelRatio || 1
    const S = 18 * dpr
    cv.width = S; cv.height = S
    c2d.clearRect(0, 0, S, S)
    const b = elBBox(el)
    if (b.w <= 0 && b.h <= 0) return
    const pad = 2 * dpr
    const scale = Math.min((S - pad * 2) / Math.max(1, b.w), (S - pad * 2) / Math.max(1, b.h))
    c2d.save()
    c2d.translate(S / 2 - (b.x + b.w / 2) * scale, S / 2 - (b.y + b.h / 2) * scale)
    c2d.scale(scale, scale)
    // Strip the blend mode: against the thumb's transparent backdrop a mode
    // like `multiply` would render nothing.
    paintElement(c2d, el.blend ? { ...el, blend: undefined } as VectorElement : el, 1, scale, false)
    c2d.restore()
  }, [el])
  return <canvas ref={ref} className="mx-1 flex-shrink-0"
    style={{ width: 18, height: 18, borderRadius: 3, background: 'rgba(255,255,255,0.08)' }} />
}

export function LayerRow({
  el, depth, selected, isGroup, collapsed, renaming, renameDraft, dnd,
  onToggleCollapse, onSelect, onStartRename, onRenameDraft, onCommitRename,
  onToggleVisible, onToggleLock, onContextMenuRow,
  onDragStartRow, onDragOverRow, onDropRow, onDragEndRow,
}: {
  el: VectorElement; depth: number; selected: boolean; isGroup: boolean
  collapsed: boolean; renaming: boolean; renameDraft: string
  dnd: 'before' | 'after' | 'inside' | null
  onToggleCollapse: () => void
  onSelect: (e: React.MouseEvent) => void
  onStartRename: () => void; onRenameDraft: (v: string) => void; onCommitRename: () => void
  onToggleVisible: (e: React.MouseEvent) => void; onToggleLock: () => void
  onContextMenuRow: (e: React.MouseEvent) => void
  onDragStartRow: () => void
  onDragOverRow: (e: React.DragEvent) => void
  onDropRow: (e: React.DragEvent) => void
  onDragEndRow: () => void
}) {
  const GroupIcon = collapsed ? Folder : FolderOpen

  return (
    <div
      draggable
      onDragStart={onDragStartRow}
      onDragOver={onDragOverRow}
      onDrop={onDropRow}
      onDragEnd={onDragEndRow}
      onClick={onSelect}
      onDoubleClick={e => { e.stopPropagation(); onStartRename() }}
      onContextMenu={onContextMenuRow}
      className="relative flex items-center pr-2 h-7 cursor-pointer group"
      style={{
        paddingLeft: 6 + depth * 13,
        background:   dnd === 'inside' ? '#e84a9030' : selected ? '#e84a9015' : 'transparent',
        borderBottom: `1px solid #2a2a2a`,
        color:        selected ? '#e84a90' : '#9e9e9e',
      }}
    >
      {/* Drop indicator (before/after) */}
      {(dnd === 'before' || dnd === 'after') && (
        <div className="absolute left-0 right-0 h-0.5 pointer-events-none" style={{ top: dnd === 'before' ? 0 : 'auto', bottom: dnd === 'after' ? 0 : 'auto', background: '#e84a90' }} />
      )}
      {isGroup
        ? <button onClick={e => { e.stopPropagation(); onToggleCollapse() }} className="w-4 flex-shrink-0 flex items-center justify-center">
            <ChevronRight size={11} style={{ transform: collapsed ? undefined : 'rotate(90deg)', transition: 'transform 0.1s' }} />
          </button>
        : <div className="w-4 flex-shrink-0 flex items-center justify-center opacity-30"><GripVertical size={11} /></div>}
      {el.type === 'symmetry'
        ? <svg width="12" height="12" viewBox="0 0 16 16" className="mx-1 flex-shrink-0" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round">
            <line x1="8" y1="1.5" x2="8" y2="14.5" strokeDasharray="2 1.6" />
            <path d="M6 4.5 L2.5 8 L6 11.5" fill="currentColor" stroke="none" />
            <path d="M10 4.5 L13.5 8 L10 11.5" fill="none" />
          </svg>
        : isGroup ? <GroupIcon size={12} className="mx-1 flex-shrink-0" /> : <ElementThumb el={el} />}
      {renaming
        ? <input
            autoFocus
            value={renameDraft}
            onChange={e => onRenameDraft(e.target.value)}
            onClick={e => e.stopPropagation()}
            onBlur={onCommitRename}
            onKeyDown={e => { if (e.key === 'Enter') onCommitRename(); if (e.key === 'Escape') onCommitRename() }}
            className="flex-1 text-[11px] px-1 py-0 rounded outline-none"
            style={{ background: '#1c1c1c', border: '1px solid #e84a90', color: '#fff' }}
          />
        : <span className="flex-1 text-[11px] truncate">{el.name}</span>}
      <div className="flex items-center gap-0.5">
        <button onClick={e => { e.stopPropagation(); onToggleVisible(e) }} className={`p-0.5 rounded ${el.visible ? 'opacity-0 group-hover:opacity-100' : ''}`}>
          {el.visible ? <Eye size={10} /> : <EyeOff size={10} style={{ opacity: 0.5 }} />}
        </button>
        <button onClick={e => { e.stopPropagation(); onToggleLock() }} className={`p-0.5 rounded ${el.locked ? '' : 'opacity-0 group-hover:opacity-100'}`}>
          {el.locked ? <Lock size={10} style={{ color: '#e84a90' }} /> : <Unlock size={10} />}
        </button>
      </div>
    </div>
  )
}