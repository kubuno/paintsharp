// Vertex editor: outliner, properties, sculpt and toolbar panels.
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import * as THREE from 'three'
import { Box, Circle, RotateCw, Move, Maximize2, Layers, Settings2, ChevronRight, ChevronDown, Eye, EyeOff, Trash2, Sun, Brush, Plus, Minimize2, FlipHorizontal, Grid3x3, Square, Hexagon, Upload, MousePointer2, Waypoints, Palette, Weight, Image as ImageIcon, Pill, Infinity as InfinityIcon, Cylinder, Torus, Cone, Merge, Boxes, Network, Sparkles, RefreshCcw, Package } from 'lucide-react'
import { RangeSlider, MenuDropdown, type MenuItem as UiMenuItem } from '@ui'
import { ColorField, useContextMenu, type CtxItem } from '../../ui'
import { DRAG_BASES, type BrushDef, type BrushSettings } from '../vertexSculpt'
import { C, TransformMode, Mode, PrimType, SymAxes, DyntopoOpts, DEFAULT_OBJECT_COLOR } from './model'
import { outlinerOrder, SceneObject, BrushGroup, BRUSH_META, FALLOFF_KINDS, FalloffIcon, brushDisplayName } from './helpers'

// ── Outliner ──────────────────────────────────────────────────────────────────
export type LucideIcon = React.ComponentType<{ size?: number; style?: React.CSSProperties }>
export const PRIM_ICONS: Record<PrimType, LucideIcon> = {
  box: Box, sphere: Circle, cylinder: Cylinder, torus: Torus, cone: Cone,
  plane: Square, icosphere: Hexagon, capsule: Pill, torusknot: InfinityIcon, custom: Boxes,
  container: Package,
}

export function OutlinerPanel({
  objects, selectedIds, activeId, onSelect, onToggle, onDelete, onRename, onRowContextMenu,
}: {
  objects:     SceneObject[]
  selectedIds: string[]
  activeId:    string | null
  onSelect:    (id: string, additive: boolean) => void
  onToggle:    (id: string) => void
  onDelete:    (id: string) => void
  onRename:    (id: string, name: string) => void
  onRowContextMenu: (e: React.MouseEvent, obj: SceneObject) => void
}) {
  const { t } = useTranslation('paintsharp')
  const [editing, setEditing] = useState<string | null>(null)
  const [draft,   setDraft]   = useState('')

  const commitRename = () => {
    if (editing && draft.trim()) onRename(editing, draft.trim())
    setEditing(null)
  }

  return (
    <div className="flex flex-col h-full" style={{ background: C.bgPanel }}>
      <div className="flex items-center px-3 py-2 border-b" style={{ borderColor: C.border }}>
        <Layers size={13} style={{ color: C.textDim, marginRight: 6 }} />
        <span className="text-xs font-medium" style={{ color: C.text }}>{t('vertex_outliner_title')}</span>
        <span className="ml-auto text-xs" style={{ color: C.textDim }}>
          {selectedIds.length > 1 ? `${selectedIds.length}/${objects.length}` : objects.length}
        </span>
      </div>
      <div className="flex-1 overflow-y-auto">
        {outlinerOrder(objects).map((obj) => {
          const Icon = PRIM_ICONS[obj.primType] ?? Box
          const isSel = selectedIds.includes(obj.id)
          const isActive = obj.id === activeId
          const nested = !!obj.parentId
          return (
            <div
              key={obj.id}
              onClick={(e) => onSelect(obj.id, e.shiftKey || e.ctrlKey)}
              onDoubleClick={() => { setEditing(obj.id); setDraft(obj.name) }}
              onContextMenu={(e) => onRowContextMenu(e, obj)}
              className="group flex items-center gap-1.5 pr-3 py-1 cursor-pointer text-xs select-none"
              style={{
                paddingLeft: nested ? 26 : 12,
                background: isSel ? C.selected : 'transparent',
                boxShadow: isActive ? `inset 2px 0 0 ${C.accent}` : undefined,
                color: obj.visible ? C.text : C.textDim,
              }}
            >
              <Icon size={11} style={{ color: isSel ? C.accent : C.textDim, flexShrink: 0 }} />
              {editing === obj.id ? (
                <input
                  autoFocus value={draft}
                  onChange={e => setDraft(e.target.value)}
                  onBlur={commitRename}
                  onKeyDown={e => { if (e.key === 'Enter') commitRename(); if (e.key === 'Escape') setEditing(null) }}
                  onClick={e => e.stopPropagation()}
                  className="flex-1 min-w-0 px-1 py-0 rounded text-xs outline-none"
                  style={{ background: C.bg, color: C.text, border: `1px solid ${C.accent}` }}
                />
              ) : (
                <span className="flex-1 truncate" title={t('vertex_rename_hint', { defaultValue: 'Double-clic pour renommer' })}>
                  {obj.name}
                </span>
              )}
              <span className="text-[10px] font-mono opacity-0 group-hover:opacity-100" style={{ color: C.textDim }}>
                {obj.mesh?.positions ? Math.round(obj.mesh.positions.length / 3) : ''}
              </span>
              <button onClick={(e) => { e.stopPropagation(); onToggle(obj.id) }} style={{ color: C.textDim }}
                      title={obj.visible ? t('vertex_ctx_hide') : t('vertex_ctx_show')}>
                {obj.visible ? <Eye size={11} /> : <EyeOff size={11} />}
              </button>
              <button onClick={(e) => { e.stopPropagation(); onDelete(obj.id) }} style={{ color: C.textDim }}
                      title={t('apex_delete_element')}>
                <Trash2 size={11} />
              </button>
            </div>
          )
        })}
      </div>
    </div>
  )
}

// ── Properties ────────────────────────────────────────────────────────────────
// Building blocks live at module scope: defining them inside the panel would
// recreate their component type on every render, remounting inputs/sliders
// mid-interaction (focus loss, broken drags).
export function PSection({ title, open, onToggle, children }: {
  title: string; open: boolean; onToggle: () => void; children: React.ReactNode
}) {
  return (
    <div>
      <button onClick={onToggle} className="flex items-center gap-1 w-full mb-1.5">
        {open
          ? <ChevronDown size={11} style={{ color: C.textDim }} />
          : <ChevronRight size={11} style={{ color: C.textDim }} />}
        <span className="text-[11px] font-medium uppercase tracking-wider" style={{ color: C.textDim }}>{title}</span>
      </button>
      {open && <div className="space-y-1">{children}</div>}
    </div>
  )
}
export function PRow({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-center gap-2">
      <span className="text-[11px] w-20 flex-shrink-0" style={{ color: C.textDim }}>{label}</span>
      <div className="flex-1">{children}</div>
    </div>
  )
}
export function PNum({ val, step = 0.1, onChange }: { val: number; step?: number; onChange?: (v: number) => void }) {
  return (
    <input type="number" defaultValue={val} step={step}
           onChange={e => onChange?.(Number(e.target.value))}
           className="w-full px-1.5 py-0.5 rounded text-xs outline-none"
           style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }} />
  )
}

export function PropertiesPanel({ selected, stats, onPatch, onSubdivide, onDecimate, onWeld, onFlipNormals }: {
  selected: SceneObject | null
  stats: { v: number; f: number } | null
  onPatch: (p: Partial<SceneObject>) => void
  onSubdivide: () => void
  onDecimate: () => void
  onWeld: () => void
  onFlipNormals: () => void
}) {
  const { t } = useTranslation('paintsharp')
  const [open, setOpen] = useState<Record<string, boolean>>({
    object: true, transform: true, material: true, mesh: true,
  })
  const toggle = (k: string) => setOpen(p => ({ ...p, [k]: !p[k] }))

  return (
    <div className="flex flex-col h-full" style={{ background: C.bgPanel }}>
      <div className="flex items-center px-3 py-2 border-b" style={{ borderColor: C.border }}>
        <Settings2 size={13} style={{ color: C.textDim, marginRight: 6 }} />
        <span className="text-xs font-medium" style={{ color: C.text }}>{t('vertex_properties_title')}</span>
      </div>
      <div className="flex-1 overflow-y-auto p-3">
        {!selected ? (
          <p className="text-xs" style={{ color: C.textDim }}>{t('vertex_select_object')}</p>
        ) : (
          <div className="space-y-3">
            <PSection open={!!open.object} onToggle={() => toggle('object')} title={t('vertex_section_object')}>
              <PRow label={t('vertex_field_name')}>
                <input defaultValue={selected.name} key={selected.id + 'n'}
                       onChange={e => onPatch({ name: e.target.value })}
                       className="w-full px-1.5 py-0.5 rounded text-xs outline-none"
                       style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }} />
              </PRow>
            </PSection>
            <PSection open={!!open.transform} onToggle={() => toggle('transform')} title={t('vertex_section_transform')}>
              <PRow label={t('vertex_field_position', { defaultValue: 'Position' })}>
                <div className="flex gap-1">
                  {([0, 1, 2] as const).map(ax => (
                    <PNum key={`${selected.id}p${ax}`} val={selected.position[ax]}
                         onChange={v => {
                           const p = [...selected.position] as [number, number, number]
                           p[ax] = v
                           onPatch({ position: p })
                         }} />
                  ))}
                </div>
              </PRow>
              <PRow label={t('vertex_field_rotation', { defaultValue: 'Rotation °' })}>
                <div className="flex gap-1">
                  {([0, 1, 2] as const).map(ax => {
                    const rot = selected.rotation ?? [0, 0, 0]
                    const deg = Math.round(THREE.MathUtils.radToDeg(rot[ax]) * 10) / 10
                    return (
                      <PNum key={`${selected.id}r${ax}`} val={deg} step={5}
                           onChange={v => {
                             const r = [...rot] as [number, number, number]
                             r[ax] = THREE.MathUtils.degToRad(v)
                             onPatch({ rotation: r })
                           }} />
                    )
                  })}
                </div>
              </PRow>
              <PRow label={t('vertex_field_scale', { defaultValue: 'Échelle' })}>
                <div className="flex gap-1">
                  {([0, 1, 2] as const).map(ax => {
                    const sc = selected.scale ?? [1, 1, 1]
                    return (
                      <PNum key={`${selected.id}s${ax}`} val={sc[ax]} step={0.1}
                           onChange={v => {
                             const s = [...sc] as [number, number, number]
                             s[ax] = v
                             onPatch({ scale: s })
                           }} />
                    )
                  })}
                </div>
              </PRow>
            </PSection>
            <PSection open={!!open.material} onToggle={() => toggle('material')} title={t('vertex_section_material')}>
              <PRow label={t('vertex_field_color')}>
                <ColorField t={t} C={C} color={selected.color ?? DEFAULT_OBJECT_COLOR} onChange={hex => onPatch({ color: hex })} height={20} style={{ width: '100%' }} />
              </PRow>
              <PRow label={t('vertex_field_roughness')}>
                <RangeSlider min={0} max={1} step={0.01} value={selected.roughness ?? 0.45}
                             onChange={v => onPatch({ roughness: v })} className="w-full"
                             accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_field_roughness')} />
              </PRow>
              <PRow label={t('vertex_field_metalness')}>
                <RangeSlider min={0} max={1} step={0.01} value={selected.metalness ?? 0.15}
                             onChange={v => onPatch({ metalness: v })} className="w-full"
                             accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_field_metalness')} />
              </PRow>
              <PRow label={t('vertex_field_opacity', { defaultValue: 'Opacité' })}>
                <RangeSlider min={0.05} max={1} step={0.01} value={selected.opacity ?? 1}
                             onChange={v => onPatch({ opacity: v >= 0.995 ? undefined : v } as Partial<SceneObject>)} className="w-full"
                             accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={t('vertex_field_opacity', { defaultValue: 'Opacité' })} />
              </PRow>
              <PRow label={t('vertex_field_shading', { defaultValue: 'Ombrage' })}>
                <div className="flex gap-1">
                  <button onClick={() => onPatch({ shadeFlat: false })}
                          className="flex-1 px-1.5 py-0.5 rounded text-[11px]"
                          style={{ background: !selected.shadeFlat ? C.accent + '33' : C.bg, color: !selected.shadeFlat ? C.accent : C.textDim, border: `1px solid ${!selected.shadeFlat ? C.accent : C.border}` }}>
                    {t('vertex_shade_smooth', { defaultValue: 'Lisse' })}
                  </button>
                  <button onClick={() => onPatch({ shadeFlat: true })}
                          className="flex-1 px-1.5 py-0.5 rounded text-[11px]"
                          style={{ background: selected.shadeFlat ? C.accent + '33' : C.bg, color: selected.shadeFlat ? C.accent : C.textDim, border: `1px solid ${selected.shadeFlat ? C.accent : C.border}` }}>
                    {t('vertex_shade_flat', { defaultValue: 'Plat' })}
                  </button>
                </div>
              </PRow>
            </PSection>
            <PSection open={!!open.mesh} onToggle={() => toggle('mesh')} title={t('vertex_section_mesh', { defaultValue: 'Maillage' })}>
              {stats && (
                <div className="flex gap-3 mb-1 text-[11px] font-mono" style={{ color: C.textDim }}>
                  <span>{t('vertex_stat_verts', { defaultValue: 'Sommets' })} : <span style={{ color: C.text }}>{stats.v.toLocaleString()}</span></span>
                  <span>{t('vertex_stat_tris',  { defaultValue: 'Triangles' })} : <span style={{ color: C.text }}>{stats.f.toLocaleString()}</span></span>
                </div>
              )}
              <div className="grid grid-cols-2 gap-1">
                <button onClick={onSubdivide}
                        className="flex items-center justify-center gap-1.5 px-2 py-1 rounded text-[11px]"
                        style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }}>
                  <Grid3x3 size={12} /> {t('vertex_subdivide', { defaultValue: 'Subdiviser' })}
                </button>
                <button onClick={onDecimate}
                        className="flex items-center justify-center gap-1.5 px-2 py-1 rounded text-[11px]"
                        style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }}>
                  <Minimize2 size={12} /> {t('vertex_decimate', { defaultValue: 'Décimer' })}
                </button>
                <button onClick={onWeld}
                        className="flex items-center justify-center gap-1.5 px-2 py-1 rounded text-[11px]"
                        style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }}>
                  <Merge size={12} /> {t('vertex_weld', { defaultValue: 'Souder' })}
                </button>
                <button onClick={onFlipNormals}
                        className="flex items-center justify-center gap-1.5 px-2 py-1 rounded text-[11px]"
                        style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }}>
                  <FlipHorizontal size={12} /> {t('vertex_flip_normals', { defaultValue: 'Inverser normales' })}
                </button>
              </div>
            </PSection>
          </div>
        )}
      </div>
    </div>
  )
}

// ── Sculpt panel ─────────────────────────────────────────────────────────────
// Full sculpt workstation: active-brush card + per-brush settings (persisted),
// grouped brush library with custom brushes (create / rename / delete), falloff
// curves, X/Y/Z symmetry and the dyntopo section.
// Module-scope building blocks (defining them inside the panel would recreate
// their component type per render, remounting the slider mid-drag).
export function SculptSlider({ label, value, min, max, step, fmt, onChange }: {
  label: string; value: number; min: number; max: number; step: number
  fmt: (v: number) => string; onChange: (v: number) => void
}) {
  return (
    <div className="mb-1.5">
      <div className="flex justify-between mb-0.5">
        <span className="text-[11px]" style={{ color: C.textDim }}>{label}</span>
        <span className="text-[11px] font-mono" style={{ color: C.accent }}>{fmt(value)}</span>
      </div>
      <RangeSlider min={min} max={max} step={step} value={value} onChange={onChange}
        className="w-full" accent={C.accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} />
    </div>
  )
}
export function SymAxisButton({ axis, symAxes, onSymAxes }: {
  axis: keyof SymAxes; symAxes: SymAxes; onSymAxes: (v: SymAxes) => void
}) {
  return (
    <button onClick={() => onSymAxes({ ...symAxes, [axis]: !symAxes[axis] })}
      className="flex-1 h-6 rounded text-[11px] font-medium uppercase"
      style={{
        background: symAxes[axis] ? C.accent + '33' : C.bg,
        color: symAxes[axis] ? C.accent : C.textDim,
        border: `1px solid ${symAxes[axis] ? C.accent : C.border}`,
      }}>
      {axis}
    </button>
  )
}

export interface SculptPanelProps {
  brushes:        BrushDef[]
  activeBrushId:  string
  settingsFor:    (id: string) => BrushSettings
  onSelectBrush:  (id: string) => void
  onPatchBrush:   (id: string, patch: Partial<BrushSettings>) => void
  onCreateBrush:  (fromId: string) => void
  onRenameBrush:  (id: string) => void
  onDeleteBrush:  (id: string) => void
  onResetBrush:   (id: string) => void
  symAxes:        SymAxes
  onSymAxes:      (v: SymAxes) => void
  dyntopo:        DyntopoOpts
  onDyntopo:      (v: DyntopoOpts) => void
  onFloodDetail:  () => void
  canFlood:       boolean
}

export function SculptPanel({
  brushes, activeBrushId, settingsFor, onSelectBrush, onPatchBrush,
  onCreateBrush, onRenameBrush, onDeleteBrush, onResetBrush,
  symAxes, onSymAxes, dyntopo, onDyntopo, onFloodDetail, canFlood,
}: SculptPanelProps) {
  const { t } = useTranslation('paintsharp')
  const ctx = useContextMenu()
  const [open, setOpen] = useState<Record<string, boolean>>({ brush: true, lib: true, sym: true, dyn: true })
  const toggle = (k: string) => setOpen(p => ({ ...p, [k]: !p[k] }))

  const active = brushes.find(b => b.id === activeBrushId) ?? brushes[0]
  const meta = BRUSH_META[active.base]
  const s = settingsFor(active.id)

  const groups: Array<{ id: BrushGroup | 'custom'; label: string; list: BrushDef[] }> = [
    { id: 'add',     label: t('vertex_group_add_brushes', { defaultValue: 'Ajouter de la matière' }),
      list: brushes.filter(b => b.builtin && !b.name && BRUSH_META[b.base].group === 'add') },
    { id: 'surface', label: t('vertex_group_surface',     { defaultValue: 'Surface' }),
      list: brushes.filter(b => b.builtin && !b.name && BRUSH_META[b.base].group === 'surface') },
    { id: 'deform',  label: t('vertex_group_deform',      { defaultValue: 'Déformer' }),
      list: brushes.filter(b => b.builtin && !b.name && BRUSH_META[b.base].group === 'deform') },
    { id: 'custom',  label: t('vertex_group_custom',      { defaultValue: 'Personnalisés' }),
      list: brushes.filter(b => !b.builtin || !!b.name) },
  ]

  const brushCtxMenu = (e: React.MouseEvent, b: BrushDef) => {
    const items: CtxItem[] = [
      { label: t('vertex_brush_duplicate', { defaultValue: 'Dupliquer en pinceau perso' }), onClick: () => onCreateBrush(b.id) },
      { label: t('vertex_brush_reset', { defaultValue: 'Réinitialiser les réglages' }), onClick: () => onResetBrush(b.id) },
    ]
    if (!b.builtin) {
      items.push('sep',
        { label: t('vertex_brush_rename', { defaultValue: 'Renommer' }), onClick: () => onRenameBrush(b.id) },
        { label: t('vertex_brush_delete', { defaultValue: 'Supprimer' }), onClick: () => onDeleteBrush(b.id), danger: true })
    }
    ctx.open(e, items)
  }

  return (
    <div className="flex flex-col h-full" style={{ background: C.bgPanel }}>
      <div className="flex items-center px-3 py-2 border-b" style={{ borderColor: C.border }}>
        <Brush size={13} style={{ color: C.textDim, marginRight: 6 }} />
        <span className="text-xs font-medium" style={{ color: C.text }}>{t('vertex_sculpt_panel', { defaultValue: 'Sculpture' })}</span>
      </div>

      <div className="flex-1 overflow-y-auto p-3 space-y-3">
        {/* Active brush + its persisted settings */}
        <PSection title={t('vertex_active_brush', { defaultValue: 'Pinceau actif' })} open={!!open.brush} onToggle={() => toggle('brush')}>
          <div className="flex items-center gap-2 mb-2">
            <div className="w-8 h-8 rounded-full flex items-center justify-center flex-shrink-0"
                 style={{ background: meta.color }}>
              <meta.Icon size={15} style={{ color: '#fff' }} />
            </div>
            <div className="min-w-0">
              <p className="text-xs font-medium truncate" style={{ color: C.text }}>{brushDisplayName(t, active)}</p>
              <p className="text-[10px]" style={{ color: C.textDim }}>
                {active.name ? `${t('vertex_brush_base', { defaultValue: 'Base' })} : ${t(meta.labelKey, { defaultValue: meta.label })}` : t('vertex_brush_builtin', { defaultValue: 'Intégré' })}
              </p>
            </div>
          </div>
          <SculptSlider label={t('vertex_radius')} value={s.radius} min={0.05} max={3} step={0.01}
            fmt={v => v.toFixed(2)} onChange={v => onPatchBrush(active.id, { radius: v })} />
          <SculptSlider label={t('vertex_strength')} value={s.strength} min={0.02} max={1} step={0.01}
            fmt={v => `${Math.round(v * 100)}%`} onChange={v => onPatchBrush(active.id, { strength: v })} />
          {!DRAG_BASES.includes(active.base) && (
            <SculptSlider label={t('vertex_spacing', { defaultValue: 'Espacement' })} value={s.spacing} min={0.05} max={1} step={0.05}
              fmt={v => `${Math.round(v * 100)}%`} onChange={v => onPatchBrush(active.id, { spacing: v })} />
          )}
          {/* Falloff curve */}
          <div className="mb-1.5">
            <span className="text-[11px] block mb-1" style={{ color: C.textDim }}>{t('vertex_falloff', { defaultValue: 'Atténuation' })}</span>
            <div className="flex gap-1">
              {FALLOFF_KINDS.map(k => (
                <button key={k} onClick={() => onPatchBrush(active.id, { falloff: k })}
                  title={t(`vertex_falloff_${k}`, { defaultValue: k })}
                  className="flex-1 h-7 rounded flex items-center justify-center"
                  style={{
                    background: s.falloff === k ? C.accent + '33' : C.bg,
                    border: `1px solid ${s.falloff === k ? C.accent : C.border}`,
                  }}>
                  <FalloffIcon kind={k} color={s.falloff === k ? C.accent : C.textDim} />
                </button>
              ))}
            </div>
          </div>
          {/* Pen pressure */}
          <div className="flex gap-2">
            {([['pressureStrength', t('vertex_pressure_strength', { defaultValue: 'Pression → force' })],
               ['pressureRadius',   t('vertex_pressure_radius',   { defaultValue: 'Pression → rayon' })]] as const).map(([key, label]) => (
              <button key={key} onClick={() => onPatchBrush(active.id, { [key]: !s[key] } as Partial<BrushSettings>)}
                className="flex-1 h-6 rounded text-[10px] px-1"
                style={{
                  background: s[key] ? C.accent + '33' : C.bg,
                  color: s[key] ? C.accent : C.textDim,
                  border: `1px solid ${s[key] ? C.accent : C.border}`,
                }}>
                {label}
              </button>
            ))}
          </div>
        </PSection>

        {/* Brush library */}
        <PSection title={t('vertex_brush_library', { defaultValue: 'Pinceaux' })} open={!!open.lib} onToggle={() => toggle('lib')}>
          {groups.map(g => (g.list.length > 0 || g.id === 'custom') && (
            <div key={g.id} className="mb-2">
              <p className="text-[10px] uppercase tracking-wider mb-1" style={{ color: C.textDim }}>{g.label}</p>
              <div className="grid grid-cols-4 gap-1">
                {g.list.map(b => {
                  const m = BRUSH_META[b.base]
                  const isActive = b.id === activeBrushId
                  return (
                    <button key={b.id}
                      onClick={() => onSelectBrush(b.id)}
                      onContextMenu={(e) => brushCtxMenu(e, b)}
                      title={`${brushDisplayName(t, b)} - ${t('vertex_brush_ctx_hint', { defaultValue: 'clic droit : options' })}`}
                      className="flex flex-col items-center gap-0.5 py-1.5 rounded"
                      style={{
                        background: isActive ? `${m.color}20` : 'transparent',
                        border: `1px solid ${isActive ? m.color : C.border}`,
                      }}>
                      <div className="w-7 h-7 rounded-full flex items-center justify-center relative"
                           style={{ background: isActive ? m.color : C.bg }}>
                        <m.Icon size={13} style={{ color: isActive ? '#fff' : m.color }} />
                        {(!b.builtin || b.name) && (
                          <Sparkles size={8} style={{ position: 'absolute', top: -2, right: -2, color: C.accent }} />
                        )}
                      </div>
                      <span className="text-[10px] leading-tight truncate w-full text-center"
                            style={{ color: isActive ? C.text : C.textDim }}>
                        {brushDisplayName(t, b)}
                      </span>
                    </button>
                  )
                })}
                {g.id === 'custom' && (
                  <button onClick={() => onCreateBrush(activeBrushId)}
                    title={t('vertex_brush_new', { defaultValue: 'Nouveau pinceau à partir de l’actif' })}
                    className="flex flex-col items-center justify-center gap-0.5 py-1.5 rounded"
                    style={{ border: `1px dashed ${C.border}`, color: C.textDim }}>
                    <Plus size={14} />
                    <span className="text-[10px]">{t('vertex_brush_new_short', { defaultValue: 'Nouveau' })}</span>
                  </button>
                )}
              </div>
            </div>
          ))}
        </PSection>

        {/* Symmetry */}
        <PSection title={t('vertex_symmetry')} open={!!open.sym} onToggle={() => toggle('sym')}>
          <div className="flex gap-1">
            <SymAxisButton axis="x" symAxes={symAxes} onSymAxes={onSymAxes} /><SymAxisButton axis="y" symAxes={symAxes} onSymAxes={onSymAxes} /><SymAxisButton axis="z" symAxes={symAxes} onSymAxes={onSymAxes} />
          </div>
        </PSection>

        {/* Dyntopo */}
        <PSection title="Dyntopo" open={!!open.dyn} onToggle={() => toggle('dyn')}>
          <button onClick={() => onDyntopo({ ...dyntopo, enabled: !dyntopo.enabled })}
            className="flex items-center justify-center gap-1.5 w-full h-7 rounded text-[11px] mb-1.5"
            style={{
              background: dyntopo.enabled ? C.accent + '33' : C.bg,
              color: dyntopo.enabled ? C.accent : C.textDim,
              border: `1px solid ${dyntopo.enabled ? C.accent : C.border}`,
            }}>
            <Network size={12} />
            {dyntopo.enabled
              ? t('vertex_dyntopo_on',  { defaultValue: 'Topologie dynamique : ON' })
              : t('vertex_dyntopo_off', { defaultValue: 'Topologie dynamique : OFF' })}
          </button>
          <SculptSlider label={t('vertex_dyntopo_detail', { defaultValue: 'Détail (taille d’arête)' })}
            value={dyntopo.detail} min={0.02} max={0.4} step={0.005}
            fmt={v => v.toFixed(3)} onChange={v => onDyntopo({ ...dyntopo, detail: v })} />
          <button onClick={onFloodDetail} disabled={!canFlood}
            className="flex items-center justify-center gap-1.5 w-full h-7 rounded text-[11px] disabled:opacity-40"
            style={{ background: C.bg, color: C.text, border: `1px solid ${C.border}` }}>
            <RefreshCcw size={12} /> {t('vertex_dyntopo_flood', { defaultValue: 'Détail uniforme (tout le maillage)' })}
          </button>
          <p className="text-[10px] leading-snug mt-1.5" style={{ color: C.textDim }}>
            {t('vertex_dyntopo_hint', { defaultValue: 'Raffine la topologie sous le pinceau pendant le trait. Les couleurs/poids/UV de l’objet sont abandonnés au premier changement de topologie.' })}
          </p>
        </PSection>

        {/* Shortcuts legend */}
        <p className="text-[10px] leading-snug" style={{ color: C.textDim }}>
          {t('vertex_sculpt_legend', { defaultValue: 'Maj = lisser · Ctrl / clic droit = inverser · [ ] = rayon · clic droit (sans glisser) = menu' })}
        </p>
      </div>
      {ctx.menu}
    </div>
  )
}

// ── Left toolbar ──────────────────────────────────────────────────────────────
export function ToolbarLeft({
  mode, transformMode, onMode, onTransform,
}: {
  mode:          Mode
  transformMode: TransformMode
  onMode:        (m: Mode) => void
  onTransform:   (m: TransformMode) => void
}) {
  const { t } = useTranslation('paintsharp')
  const Btn = ({ active, onClick, title, children }: {
    active: boolean; onClick: () => void; title: string; children: React.ReactNode
  }) => (
    <button
      onClick={onClick}
      title={title}
      className="w-8 h-8 flex items-center justify-center rounded transition-colors"
      style={{ background: active ? C.accent : 'transparent', color: active ? '#fff' : C.textDim }}
    >
      {children}
    </button>
  )

  const Sep = () => <div className="w-6 h-px my-1" style={{ background: C.border }} />

  return (
    <>
      {/* Transforms (Object Mode) */}
      <span className="text-[10px] uppercase tracking-widest mb-0.5" style={{ color: C.textDim }}>{t('vertex_group_object')}</span>
      <Btn active={mode === 'object' && transformMode === 'translate'}
           onClick={() => { onMode('object'); onTransform('translate') }}
           title={`${t('vertex_tool_move')} (G)`}>
        <Move size={14} />
      </Btn>
      <Btn active={mode === 'object' && transformMode === 'rotate'}
           onClick={() => { onMode('object'); onTransform('rotate') }}
           title={`${t('vertex_tool_rotate')} (R)`}>
        <RotateCw size={14} />
      </Btn>
      <Btn active={mode === 'object' && transformMode === 'scale'}
           onClick={() => { onMode('object'); onTransform('scale') }}
           title={`${t('vertex_tool_scale')} (S)`}>
        <Maximize2 size={14} />
      </Btn>

      <Sep />

      {/* Mode shortcuts (the full selector lives in the options bar) */}
      <Btn active={mode === 'edit'}         onClick={() => onMode('edit')}         title={`${t('vertex_mode_edit')} (2 / Tab)`}><Waypoints size={15} /></Btn>
      <Btn active={mode === 'sculpt'}       onClick={() => onMode('sculpt')}       title={`${t('vertex_mode_sculpt_m')} (3)`}><Brush size={15} /></Btn>
      <Btn active={mode === 'vertex_paint'} onClick={() => onMode('vertex_paint')} title={`${t('vertex_mode_vpaint')} (4)`}><Palette size={15} /></Btn>
      <Btn active={mode === 'weight_paint'} onClick={() => onMode('weight_paint')} title={`${t('vertex_mode_wpaint')} (5)`}><Weight size={15} /></Btn>
      <Btn active={mode === 'texture_paint'}onClick={() => onMode('texture_paint')}title={`${t('vertex_mode_tpaint')} (6)`}><ImageIcon size={15} /></Btn>

      <Sep />

      {/* Quick lighting */}
      <Btn active={false} onClick={() => {}} title={t('vertex_tool_light')}>
        <Sun size={13} style={{ color: C.textDim }} />
      </Btn>
    </>
  )
}

// ── Blender-style mode selector ───────────────────────────────────────────────
export const MODE_LIST: { id: Mode; labelKey: string; Icon: React.ComponentType<{ size?: number; style?: React.CSSProperties }> }[] = [
  { id: 'object',        labelKey: 'vertex_mode_object', Icon: MousePointer2 },
  { id: 'edit',          labelKey: 'vertex_mode_edit',   Icon: Waypoints },
  { id: 'sculpt',        labelKey: 'vertex_mode_sculpt_m', Icon: Brush },
  { id: 'vertex_paint',  labelKey: 'vertex_mode_vpaint', Icon: Palette },
  { id: 'weight_paint',  labelKey: 'vertex_mode_wpaint', Icon: Weight },
  { id: 'texture_paint', labelKey: 'vertex_mode_tpaint', Icon: ImageIcon },
]

export function ModeDropdown({ mode, onMode }: { mode: Mode; onMode: (m: Mode) => void }) {
  const { t } = useTranslation('paintsharp')
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null)
  const cur = MODE_LIST.find(m => m.id === mode)!
  return (
    <div style={{ minWidth: 150 }}>
      <button
        onClick={e => {
          const r = e.currentTarget.getBoundingClientRect()
          setPos(p => p ? null : { top: r.bottom + 4, left: r.left })
        }}
        className="flex items-center gap-2 px-2.5 h-7 rounded text-xs w-full"
        style={{ background: C.panel, color: C.text, border: `1px solid ${C.border}` }}>
        <cur.Icon size={14} style={{ color: C.accent }} />
        <span className="flex-1 text-left">{t(cur.labelKey)}</span>
        <ChevronDown size={13} style={{ color: C.textDim }} />
      </button>
      {pos && (
        <MenuDropdown theme="dark" pos={{ ...pos, minWidth: 200 }} onClose={() => setPos(null)}
          items={MODE_LIST.map<UiMenuItem>(m => ({
            type: 'action',
            label: t(m.labelKey),
            icon: <m.Icon size={14} />,
            checked: m.id === mode,
            onClick: () => onMode(m.id),
          }))} />
      )}
    </div>
  )
}

// ── Primitive catalogue (shared by the Add menu / dropdown / context menu) ─────
export function primCatalog(t: ReturnType<typeof useTranslation>['t']): Array<{ type: PrimType; label: string; Icon: LucideIcon }> {
  return [
    { type: 'box',       label: t('vertex_prim_box'),                                        Icon: Box },
    { type: 'sphere',    label: t('vertex_prim_sphere'),                                     Icon: Circle },
    { type: 'icosphere', label: t('vertex_prim_icosphere', { defaultValue: 'Icosphère' }),   Icon: Hexagon },
    { type: 'cylinder',  label: t('vertex_prim_cylinder'),                                   Icon: Cylinder },
    { type: 'cone',      label: t('vertex_prim_cone', { defaultValue: 'Cône' }),             Icon: Cone },
    { type: 'capsule',   label: t('vertex_prim_capsule', { defaultValue: 'Capsule' }),       Icon: Pill },
    { type: 'torus',     label: t('vertex_prim_torus'),                                      Icon: Torus },
    { type: 'torusknot', label: t('vertex_prim_torusknot', { defaultValue: 'Nœud torique' }), Icon: InfinityIcon },
    { type: 'plane',     label: t('vertex_prim_plane', { defaultValue: 'Plan' }),            Icon: Square },
  ]
}

// Compact "Add" dropdown button for the options bar.
export function AddObjectButton({ onAdd, onImport }: { onAdd: (type: PrimType) => void; onImport: () => void }) {
  const { t } = useTranslation('paintsharp')
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null)
  return (
    <>
      <button
        onClick={e => {
          const r = e.currentTarget.getBoundingClientRect()
          setPos(p => p ? null : { top: r.bottom + 4, left: r.left })
        }}
        className="flex items-center gap-1.5 px-2.5 h-7 rounded text-xs"
        style={{ background: C.panel, color: C.text, border: `1px solid ${C.border}` }}>
        <Plus size={14} style={{ color: C.accent }} />
        {t('vertex_add_label')}
        <ChevronDown size={13} style={{ color: C.textDim }} />
      </button>
      {pos && (
        <MenuDropdown theme="dark" pos={{ ...pos, minWidth: 200 }} onClose={() => setPos(null)}
          items={[
            ...primCatalog(t).map<UiMenuItem>(p => ({
              type: 'action', label: p.label, icon: <p.Icon size={14} />, onClick: () => onAdd(p.type),
            })),
            { type: 'separator' },
            { type: 'action', label: t('vertex_import', { defaultValue: 'Importer un maillage…' }), icon: <Upload size={14} />, onClick: onImport },
          ]} />
      )}
    </>
  )
}
