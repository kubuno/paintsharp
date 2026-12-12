import { useState } from 'react'
import type { TFunction } from 'i18next'
import { ChevronRight, SlidersHorizontal, Wand2, Check, RotateCcw, Sun, Contrast, Droplet, Palette as PaletteIcon, Sparkles } from 'lucide-react'
import { RangeSlider, FloatingWindow } from '@ui'
import { C } from '../../ui'
import { type FilterDef } from '../layerFilters'
import { type Adjust } from '../imaging/adjustments'
import { type Filter } from '../imaging/filters'

// ── Parametric filter dialog (floating, live preview) ─────────────────────────
export function FilterDialog({ def, values, preview, accent, t, onChange, onTogglePreview, onApply, onCancel }: {
  def: FilterDef
  values: Record<string, number>
  preview: boolean
  accent: string
  t: (k: string) => string
  onChange: (v: Record<string, number>) => void
  onTogglePreview: (on: boolean) => void
  onApply: () => void
  onCancel: () => void
}) {
  const set = (key: string, step: number) => (v: number) => {
    // Snap fractional-step params to their step so the number field stays clean.
    const snapped = step < 1 ? Math.round(v / step) * step : Math.round(v)
    onChange({ ...values, [key]: snapped })
  }
  return (
    <FloatingWindow
      title={t(def.nameKey)}
      icon={<SlidersHorizontal size={13} style={{ color: accent }} />}
      onClose={onCancel}
      defaultWidth={320}
      resizable={false}
    >
      <div className="flex flex-col gap-3 p-3" style={{ color: '#e0e0e0' }}>
        {def.params.map(p => (
          <div key={p.key} className="flex items-center gap-2">
            <span className="text-[11px] w-24 flex-shrink-0 capitalize" style={{ color: '#b0b0b0' }}>{t(p.labelKey)}</span>
            <RangeSlider min={p.min} max={p.max} step={p.step} value={values[p.key]} onChange={set(p.key, p.step)}
                   className="flex-1" accent={accent} trackColor="rgba(255,255,255,0.15)" aria-label={t(p.labelKey)} />
            <input type="number" min={p.min} max={p.max} step={p.step} value={values[p.key]}
                   onChange={e => set(p.key, p.step)(+e.target.value)}
                   className="w-14 h-6 text-[11px] text-center rounded outline-none"
                   style={{ background: '#2c2c2c', border: '1px solid #3a3a3a', color: '#e0e0e0' }} />
          </div>
        ))}
        <label className="flex items-center gap-2 text-[11px] cursor-pointer select-none mt-1" style={{ color: '#b0b0b0' }}>
          <input type="checkbox" checked={preview} onChange={e => onTogglePreview(e.target.checked)} style={{ accentColor: accent }} />
          {t('filt_preview')}
        </label>
        {/* Both actions share one width class so Cancel and Apply line up (project rule). */}
        <div className="flex justify-end gap-2 mt-1">
          <button onClick={onCancel} className="px-3 h-7 min-w-[88px] text-[11px] rounded"
                  style={{ background: '#333', color: '#ddd', border: '1px solid #444' }}>{t('common_cancel')}</button>
          <button onClick={onApply} className="px-3 h-7 min-w-[88px] text-[11px] rounded"
                  style={{ background: accent, color: '#fff' }}>{t('filt_apply')}</button>
        </div>
      </div>
    </FloatingWindow>
  )
}

export function BrushSlider({ label, value, min, max, unit, onChange, accent }: {
  label:string; value:number; min:number; max:number; unit:string
  onChange:(v:number)=>void; accent:string
}) {
  return (
    <div className="flex items-center gap-2">
      <span className="text-[10px] w-14 flex-shrink-0" style={{ color:'#9e9e9e' }}>{label}</span>
      <RangeSlider min={min} max={max} value={value} onChange={onChange}
             className="flex-1" accent={accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} />
      <input type="number" min={min} max={max} value={value}
             onChange={e => onChange(+e.target.value)}
             className="w-10 h-5 text-[10px] text-center rounded outline-none"
             style={{ background:'#2c2c2c', border:`1px solid #3a3a3a`, color:'#e0e0e0' }} />
      <span className="text-[10px] w-4" style={{ color:'#5a5a5a' }}>{unit}</span>
    </div>
  )
}

// ── Bipolar slider (centered at 0, for adjustments) ───────────────────────────
export function AdjSlider({ label, icon:Icon, value, min, max, onChange, accent }: {
  label:string; icon?:React.ComponentType<{size?:number;style?:React.CSSProperties}>
  value:number; min:number; max:number; onChange:(v:number)=>void; accent:string
}) {
  return (
    <div className="flex items-center gap-2">
      <span className="flex items-center gap-1 w-[68px] flex-shrink-0 text-[10px]" style={{ color:'#9e9e9e' }}>
        {Icon && <Icon size={10} style={{ color:'#7a7a7a' }} />}{label}
      </span>
      <RangeSlider min={min} max={max} value={value} onChange={onChange}
             className="flex-1" accent={accent} trackColor="rgba(255,255,255,0.15)" aria-label={label} />
      <input type="number" min={min} max={max} value={value}
             onChange={e => onChange(Math.max(min,Math.min(max,+e.target.value)))}
             className="w-10 h-5 text-[10px] text-center rounded outline-none"
             style={{ background:'#2c2c2c', border:`1px solid #3a3a3a`, color:'#e0e0e0' }} />
    </div>
  )
}

// ── Adjustments / Filters panel ───────────────────────────────────────────────
export function AdjustmentsPanel({
  t, adjust, setAdjust, invert, setInvert, gray, setGray, dirty, canEdit, onApply, onReset, bare,
}: {
  t: TFunction
  adjust: Adjust; setAdjust: React.Dispatch<React.SetStateAction<Adjust>>
  invert: boolean; setInvert: (v:boolean)=>void
  gray: boolean; setGray: (v:boolean)=>void
  dirty: boolean; canEdit: boolean
  onApply: ()=>void; onReset: ()=>void
  bare?: boolean
}) {
  const [open, setOpen] = useState(true)
  const isOpen = bare || open
  const C2 = C
  const set = (k: keyof Adjust) => (v: number) => setAdjust(a => ({ ...a, [k]: v }))

  return (
    <div style={{ borderBottom:`1px solid ${C2.border}` }}>
      {!bare && (
      <div className="flex items-center px-2 flex-shrink-0"
           style={{ height:28, background:C2.toolbar, borderBottom:open?`1px solid ${C2.border}`:'none' }}>
        <button onClick={() => setOpen(v=>!v)} className="flex items-center gap-1.5 flex-1">
          <Wand2 size={11} style={{ color:C2.textDim }} />
          <span className="text-[11px] font-medium" style={{ color:'#c0c0c0' }}>{t('layer_panel_adjust')}</span>
          {dirty && <span style={{ width:5, height:5, borderRadius:'50%', background:C2.accent }} />}
          <ChevronRight size={10} style={{ color:C2.textDim, transform:open?'rotate(90deg)':undefined, transition:'transform .1s' }} />
        </button>
      </div>
      )}
      {isOpen && (
        <div className="p-3 space-y-2.5">
          {!canEdit ? (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_adjust_no_layer')}</p>
          ) : (
            <>
              <AdjSlider label={t('layer_adjust_brightness')} icon={Sun}        value={adjust.brightness} min={-100} max={100} onChange={set('brightness')} accent={C2.accent} />
              <AdjSlider label={t('layer_adjust_contrast')}   icon={Contrast}   value={adjust.contrast}   min={-100} max={100} onChange={set('contrast')}   accent={C2.accent} />
              <AdjSlider label={t('layer_adjust_saturation')} icon={Droplet}    value={adjust.saturation} min={-100} max={100} onChange={set('saturation')} accent={C2.accent} />
              <AdjSlider label={t('layer_adjust_hue')}        icon={PaletteIcon} value={adjust.hue}        min={-180} max={180} onChange={set('hue')}        accent={C2.accent} />
              <AdjSlider label={t('layer_adjust_exposure')}   icon={Sun}        value={adjust.exposure}   min={-100} max={100} onChange={set('exposure')}   accent={C2.accent} />

              {/* Toggles */}
              <div className="flex gap-1.5 pt-0.5">
                <button onClick={() => setInvert(!invert)}
                        className="flex-1 text-[10px] py-1 rounded transition-colors"
                        style={{ background: invert ? C2.accent : '#2c2c2c', color: invert ? '#fff' : C2.textDim, border:`1px solid ${invert?C2.accent:'#3a3a3a'}` }}>
                  {t('layer_adjust_invert')}
                </button>
                <button onClick={() => setGray(!gray)}
                        className="flex-1 text-[10px] py-1 rounded transition-colors"
                        style={{ background: gray ? C2.accent : '#2c2c2c', color: gray ? '#fff' : C2.textDim, border:`1px solid ${gray?C2.accent:'#3a3a3a'}` }}>
                  {t('layer_adjust_grayscale')}
                </button>
              </div>

              {/* Apply / Reset */}
              <div className="flex gap-1.5 pt-1">
                <button onClick={onApply} disabled={!dirty}
                        className="flex-1 flex items-center justify-center gap-1 text-[10px] py-1.5 rounded transition-colors disabled:opacity-40"
                        style={{ background:C2.accent, color:'#fff' }}>
                  <Check size={11} /> {t('layer_adjust_apply')}
                </button>
                <button onClick={onReset} disabled={!dirty}
                        className="flex items-center justify-center gap-1 text-[10px] py-1.5 px-2.5 rounded transition-colors disabled:opacity-40"
                        style={{ background:'#2c2c2c', color:C2.textDim, border:'1px solid #3a3a3a' }}>
                  <RotateCcw size={11} /> {t('layer_adjust_reset')}
                </button>
              </div>
              <p className="text-[10px] leading-snug" style={{ color:'#666' }}>{t('layer_adjust_hint')}</p>
            </>
          )}
        </div>
      )}
    </div>
  )
}

// ── Filters panel (blur / sharpen / noise) ────────────────────────────────────
export function FiltersPanel({
  t, filter, setFilter, dirty, canEdit, onApply, onReset, bare,
}: {
  t: TFunction
  filter: Filter; setFilter: React.Dispatch<React.SetStateAction<Filter>>
  dirty: boolean; canEdit: boolean
  onApply: ()=>void; onReset: ()=>void
  bare?: boolean
}) {
  const [open, setOpen] = useState(false)
  const isOpen = bare || open
  const C2 = C
  const set = (k: keyof Filter) => (v: number) => setFilter(f => ({ ...f, [k]: v }))
  return (
    <div style={{ borderBottom:`1px solid ${C2.border}` }}>
      {!bare && (
      <div className="flex items-center px-2 flex-shrink-0"
           style={{ height:28, background:C2.toolbar, borderBottom:open?`1px solid ${C2.border}`:'none' }}>
        <button onClick={() => setOpen(v=>!v)} className="flex items-center gap-1.5 flex-1">
          <Sparkles size={11} style={{ color:C2.textDim }} />
          <span className="text-[11px] font-medium" style={{ color:'#c0c0c0' }}>{t('layer_panel_filters')}</span>
          {dirty && <span style={{ width:5, height:5, borderRadius:'50%', background:C2.accent }} />}
          <ChevronRight size={10} style={{ color:C2.textDim, transform:open?'rotate(90deg)':undefined, transition:'transform .1s' }} />
        </button>
      </div>
      )}
      {isOpen && (
        <div className="p-3 space-y-2.5">
          {!canEdit ? (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_adjust_no_layer')}</p>
          ) : (
            <>
              <BrushSlider label={t('layer_filter_blur')}    value={filter.blur}    min={0} max={20}  unit="px" onChange={set('blur')}    accent={C2.accent} />
              <BrushSlider label={t('layer_filter_sharpen')} value={filter.sharpen} min={0} max={100} unit="%"  onChange={set('sharpen')} accent={C2.accent} />
              <BrushSlider label={t('layer_filter_noise')}   value={filter.noise}   min={0} max={100} unit="%"  onChange={set('noise')}   accent={C2.accent} />
              <div className="flex gap-1.5 pt-1">
                <button onClick={onApply} disabled={!dirty}
                        className="flex-1 flex items-center justify-center gap-1 text-[10px] py-1.5 rounded transition-colors disabled:opacity-40"
                        style={{ background:C2.accent, color:'#fff' }}>
                  <Check size={11} /> {t('layer_adjust_apply')}
                </button>
                <button onClick={onReset} disabled={!dirty}
                        className="flex items-center justify-center gap-1 text-[10px] py-1.5 px-2.5 rounded transition-colors disabled:opacity-40"
                        style={{ background:'#2c2c2c', color:C2.textDim, border:'1px solid #3a3a3a' }}>
                  <RotateCcw size={11} /> {t('layer_adjust_reset')}
                </button>
              </div>
              <p className="text-[10px] leading-snug" style={{ color:'#666' }}>{t('layer_adjust_hint')}</p>
            </>
          )}
        </div>
      )}
    </div>
  )
}
