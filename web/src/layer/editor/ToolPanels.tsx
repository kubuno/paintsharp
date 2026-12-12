import { useEffect, useRef, useState } from 'react'
import type { TFunction } from 'i18next'
import { Brush, ChevronRight, SlidersHorizontal, PenTool, Fingerprint } from 'lucide-react'
import { FloatingWindow, Toggle } from '@ui'
import { C } from '../../ui'
import { BRUSH_CATEGORIES, BRUSH_PRESETS, DEFAULT_BRUSH, type BrushPreset, type BrushDyn } from '../paint/brushPresets'
import { paintPreviewStroke } from '../paint/brushPreview'
import { BrushSlider } from './AdjustPanels'
import type { Tool } from './types'

// ── Tool properties ───────────────────────────────────────────────────────────
export const toolLabel = (t: TFunction, tool: Tool): string => ({
  select: t('layer_toolname_select'), brush: t('layer_toolname_brush'),
  eraser: t('layer_toolname_eraser'), eyedrop: t('layer_toolname_eyedrop'),
  fill: t('layer_toolname_fill'), hand: t('layer_toolname_hand'),
  crop: t('layer_toolname_crop'), text: t('layer_toolname_text'),
  'rect-sel': t('layer_toolname_rect_sel'), 'ellipse-sel': t('layer_toolname_ellipse_sel'),
  lasso: t('layer_tool_lasso'), magic: t('layer_tool_magic'), transform: t('layer_tool_transform'),
  zoom: t('layer_tool_zoom'), rotate: t('layer_tool_rotate'),
}[tool] ?? '')

export function ToolProps({ t, tool, brushSize,setBrushSize, brushHard,setBrushHard, brushOpac,setBrushOpac, brushFlow,setBrushFlow, pressureSens,setPressureSens, stabilizer,setStabilizer, inputKind, inputPressure, brushPreset, onSelectBrush, brushSelOpen, setBrushSelOpen, bare }: {
  t: TFunction
  tool: Tool; brushSize:number; setBrushSize:(v:number)=>void
  brushHard:number; setBrushHard:(v:number)=>void
  brushOpac:number; setBrushOpac:(v:number)=>void
  brushFlow:number; setBrushFlow:(v:number)=>void
  pressureSens:boolean; setPressureSens:(v:boolean)=>void
  stabilizer:number; setStabilizer:(v:number)=>void
  inputKind:'pen'|'touch'|'mouse'|null; inputPressure:number
  brushPreset:string; onSelectBrush:(id:string)=>void
  brushSelOpen:boolean; setBrushSelOpen:(v:boolean)=>void
  bare?: boolean
}) {
  const [open, setOpen] = useState(true)
  const isOpen = bare || open
  const C2 = C
  const activePreset = BRUSH_PRESETS.find(b => b.id === brushPreset) ?? DEFAULT_BRUSH

  return (
    <div style={{ borderBottom:`1px solid ${C2.border}` }}>
      {!bare && (
      <div className="flex items-center px-2 flex-shrink-0"
           style={{ height:28, background:C2.toolbar, borderBottom:open?`1px solid ${C2.border}`:'none' }}>
        <button onClick={() => setOpen(v=>!v)} className="flex items-center gap-1.5 flex-1">
          <SlidersHorizontal size={11} style={{ color:C2.textDim }} />
          <span className="text-[11px] font-medium" style={{ color:'#c0c0c0' }}>
            {toolLabel(t, tool)}
          </span>
          <ChevronRight size={10} style={{ color:C2.textDim, transform:open?'rotate(90deg)':undefined, transition:'transform .1s' }} />
        </button>
      </div>
      )}
      {isOpen && (
        <div className="p-3 space-y-2.5">
          {tool==='brush' && (
            <BrushPicker t={t} activeId={brushPreset} active={activePreset}
                         open={brushSelOpen} setOpen={setBrushSelOpen}
                         onSelect={onSelectBrush} C2={C2} />
          )}
          {(tool==='brush'||tool==='eraser') && (
            <>
              <BrushSlider label={t('layer_brush_size')}     value={brushSize}  min={1}   max={500} unit="px" onChange={setBrushSize} accent={C2.accent} />
              <BrushSlider label={t('layer_brush_hardness')} value={brushHard}  min={0}   max={100} unit="%" onChange={setBrushHard} accent={C2.accent} />
              <BrushSlider label={t('layer_brush_opacity')}  value={brushOpac}  min={0}   max={100} unit="%" onChange={setBrushOpac} accent={C2.accent} />
              <BrushSlider label={t('layer_brush_flow')}     value={brushFlow}  min={1}   max={100} unit="%" onChange={setBrushFlow} accent={C2.accent} />
              <BrushSlider label={t('layer_brush_stabilizer')} value={stabilizer} min={0} max={100} unit="%" onChange={setStabilizer} accent={C2.accent} />
              {/* Pressure sensitivity toggle */}
              <div className="flex items-center justify-between pt-0.5">
                <span className="text-[10px] flex items-center gap-1" style={{ color:C2.textDim }}>
                  {t('layer_pen_pressure')}
                  {(inputKind === 'pen' || inputKind === 'touch') && (
                    <span className="flex items-center gap-0.5" style={{ color:C2.accent }}
                          title={inputKind === 'pen' ? t('layer_pen_detected') : t('layer_touch_detected')}>
                      {inputKind === 'pen' ? <PenTool size={9} /> : <Fingerprint size={9} />}
                      <span className="text-[10px]">{Math.round(inputPressure*100)}%</span>
                    </span>
                  )}
                </span>
                <button
                  onClick={() => setPressureSens(!pressureSens)}
                  title={pressureSens ? t('layer_pressure_disable') : t('layer_pressure_enable')}
                  style={{
                    fontSize: 9, fontWeight: 600, letterSpacing: '0.05em',
                    padding: '2px 7px', borderRadius: 4,
                    background: pressureSens ? C2.accent : '#333',
                    color: pressureSens ? '#fff' : C2.textDim,
                    border: `1px solid ${pressureSens ? C2.accent : '#444'}`,
                    cursor: 'pointer', transition: 'all .15s',
                  }}
                >
                  {pressureSens ? t('layer_toggle_on') : t('layer_toggle_off')}
                </button>
              </div>
            </>
          )}
          {(tool==='fill') && (
            <BrushSlider label={t('layer_brush_opacity')} value={brushOpac} min={0} max={100} unit="%" onChange={setBrushOpac} accent={C2.accent} />
          )}
          {(tool==='select'||tool==='rect-sel'||tool==='ellipse-sel') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_hint_select')}</p>
          )}
          {(tool==='eyedrop') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_hint_eyedrop')}</p>
          )}
          {(tool==='hand') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_hint_hand')}</p>
          )}
          {(tool==='text') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_text_hint')}</p>
          )}
          {(tool==='crop') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_crop_hint')}</p>
          )}
          {(tool==='lasso'||tool==='magic') && (
            <p className="text-[11px]" style={{ color:C2.textDim }}>{t('layer_sel_mode_hint')}</p>
          )}
        </div>
      )}
    </div>
  )
}

// ── Brush preset picker (Procreate-style grid) ────────────────────────────────
export function BrushPicker({ t, activeId, active, open, setOpen, onSelect, C2 }: {
  t: TFunction
  activeId: string
  active: BrushPreset
  open: boolean
  setOpen: (v:boolean)=>void
  onSelect: (id:string)=>void
  C2: { toolbar:string; border:string; accent:string; text:string; textDim:string }
}) {
  const ActiveIcon = active.Icon
  return (
    <div>
      {/* Current brush button */}
      <button onClick={() => setOpen(!open)}
              className="w-full flex items-center gap-2 px-2 py-1.5 rounded transition-colors"
              style={{ background:'#2c2c2c', border:`1px solid ${open?C2.accent:'#3a3a3a'}` }}>
        <span className="w-6 h-6 rounded flex items-center justify-center flex-shrink-0"
              style={{ background:C2.accent+'22', color:C2.accent }}>
          <ActiveIcon size={13} />
        </span>
        <span className="flex-1 text-left text-[11px]" style={{ color:C2.text }}>
          {t(active.nameKey)}
        </span>
        <ChevronRight size={11}
                      style={{ color:C2.textDim, transform:open?'rotate(90deg)':undefined, transition:'transform .12s' }} />
      </button>

      {/* Grid of presets */}
      {open && (
        <div className="grid grid-cols-3 gap-1.5 mt-2">
          {BRUSH_PRESETS.map(bp => {
            const Icon = bp.Icon
            const isActive = bp.id === activeId
            return (
              <button key={bp.id} onClick={() => onSelect(bp.id)} title={t(bp.nameKey)}
                      className="flex flex-col items-center justify-center gap-1 rounded py-2 transition-colors"
                      style={{
                        background: isActive ? C2.accent+'22' : '#262626',
                        border: `1px solid ${isActive ? C2.accent : '#333'}`,
                        color: isActive ? C2.accent : C2.textDim,
                      }}>
                <Icon size={16} />
                <span className="text-[10px] leading-tight text-center px-0.5"
                      style={{ color: isActive ? C2.accent : C2.textDim }}>
                  {t(bp.nameKey)}
                </span>
              </button>
            )
          })}
        </div>
      )}
    </div>
  )
}

// ── Brush studio (Procreate-style selector + live stroke preview) ─────────────
// Tiny stroke thumbnail rendered inside the toolbar trigger button.
export function BrushTriggerThumb({ brush, dyn, size, opac, flow }: {
  brush: BrushPreset; dyn: BrushDyn; size: number; opac: number; flow: number
}) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const cv = ref.current; if (!cv) return
    const dpr = Math.min(2, window.devicePixelRatio || 1)
    cv.width = 24 * dpr; cv.height = 24 * dpr
    const merged = { ...brush, ...dyn }
    paintPreviewStroke(cv, merged, Math.min(10, size) * dpr, opac, flow, '#d6d6d6')
  }, [brush, dyn, size, opac, flow])
  return <canvas ref={ref} style={{ width: 24, height: 24 }} />
}

// A brush-library card's stroke preview (uses the preset's own default character).
export function BrushThumb({ brush, color, w = 132, h = 34 }: { brush: BrushPreset; color: string; w?: number; h?: number }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const cv = ref.current; if (!cv) return
    const dpr = Math.min(2, window.devicePixelRatio || 1)
    cv.width = w * dpr; cv.height = h * dpr
    paintPreviewStroke(cv, brush, brush.defaultSize * dpr, 100, Math.round(brush.flow * 100), color)
  }, [brush, color, w, h])
  return <canvas ref={ref} style={{ width: w, height: h }} />
}

export function BrushStudio({
  t, accent, color, activeId, dyn, size, hard, opac, flow, stabilizer,
  onSelect, onSetDyn, onSetSize, onSetHard, onSetOpac, onSetFlow, onSetStabilizer, onClose,
}: {
  t: TFunction; accent: string; color: string; activeId: string; dyn: BrushDyn
  size: number; hard: number; opac: number; flow: number; stabilizer: number
  onSelect: (id: string) => void; onSetDyn: (d: BrushDyn) => void
  onSetSize: (v: number) => void; onSetHard: (v: number) => void; onSetOpac: (v: number) => void
  onSetFlow: (v: number) => void; onSetStabilizer: (v: number) => void; onClose: () => void
}) {
  const preview = useRef<HTMLCanvasElement>(null)
  const preset = BRUSH_PRESETS.find(b => b.id === activeId) ?? DEFAULT_BRUSH
  const merged: BrushPreset = { ...preset, hardness: hard, ...dyn }
  // Repaint the big preview whenever the live brush or its size/opacity/flow change.
  useEffect(() => {
    const cv = preview.current; if (!cv) return
    const dpr = Math.min(2, window.devicePixelRatio || 1)
    cv.width = 300 * dpr; cv.height = 96 * dpr
    paintPreviewStroke(cv, merged, size * dpr, opac, flow, color)
  }, [merged, size, opac, flow, color])
  const set = (patch: Partial<BrushDyn>) => onSetDyn({ ...dyn, ...patch })
  const Toggle = ({ on, onClick, label }: { on: boolean; onClick: () => void; label: string }) => (
    <button onClick={onClick}
            className="flex items-center justify-between px-2 py-1.5 rounded text-[11px]"
            style={{ background: '#262626', border: `1px solid ${on ? accent : '#333'}`, color: on ? accent : '#9e9e9e' }}>
      <span>{label}</span>
      <span style={{ fontSize: 9, fontWeight: 600, padding: '1px 6px', borderRadius: 3,
                     background: on ? accent : '#333', color: on ? '#fff' : '#9e9e9e' }}>
        {on ? t('layer_toggle_on') : t('layer_toggle_off')}
      </span>
    </button>
  )
  return (
    <FloatingWindow
      title={t('layer_brush_studio')}
      icon={<Brush size={13} style={{ color: accent }} />}
      onClose={onClose}
      defaultWidth={620} defaultHeight={470} minWidth={520} minHeight={380}
    >
      <div className="flex h-full min-h-0" style={{ color: '#e0e0e0' }}>
        {/* Library (left) */}
        <div className="w-[188px] flex-shrink-0 overflow-y-auto py-2" style={{ borderRight: '1px solid #333' }}>
          {BRUSH_CATEGORIES.map(cat => {
            const catKey = `layer_brushcat_${cat}`
            const brushes = BRUSH_PRESETS.filter(b => b.category === catKey)
            if (!brushes.length) return null
            return (
              <div key={cat} className="mb-2">
                <div className="px-3 py-1 text-[10px] uppercase tracking-wide" style={{ color: '#6e6e6e' }}>{t(catKey)}</div>
                {brushes.map(b => {
                  const isActive = b.id === activeId
                  return (
                    <button key={b.id} onClick={() => onSelect(b.id)} title={t(b.nameKey)}
                            className="w-full flex flex-col gap-0.5 px-3 py-1.5 text-left transition-colors"
                            style={{ background: isActive ? accent + '22' : 'transparent' }}>
                      <span className="text-[10px]" style={{ color: isActive ? accent : '#c0c0c0' }}>{t(b.nameKey)}</span>
                      <span className="rounded overflow-hidden" style={{ background: '#1b1b1b' }}>
                        <BrushThumb brush={b} color={isActive ? color : '#c0c0c0'} />
                      </span>
                    </button>
                  )
                })}
              </div>
            )
          })}
        </div>
        {/* Settings (right) */}
        <div className="flex-1 min-w-0 overflow-y-auto p-3 space-y-2.5">
          {/* Live preview */}
          <div className="rounded flex items-center justify-center" style={{ background: '#f4f4f4', border: '1px solid #333' }}>
            <canvas ref={preview} style={{ width: 300, height: 96 }} />
          </div>
          <div className="text-[11px] font-medium" style={{ color: accent }}>{t(preset.nameKey)}</div>
          <BrushSlider label={t('layer_brush_size')}      value={size} min={1} max={500} unit="px" onChange={onSetSize} accent={accent} />
          <BrushSlider label={t('layer_brush_hardness')}  value={hard} min={0} max={100} unit="%"  onChange={onSetHard} accent={accent} />
          <BrushSlider label={t('layer_brush_opacity')}   value={opac} min={0} max={100} unit="%"  onChange={onSetOpac} accent={accent} />
          <BrushSlider label={t('layer_brush_flow')}      value={flow} min={1} max={100} unit="%"  onChange={onSetFlow} accent={accent} />
          <div className="text-[10px] uppercase tracking-wide pt-1" style={{ color: '#6e6e6e' }}>{t('layer_brush_dynamics')}</div>
          <BrushSlider label={t('layer_brush_spacing')}       value={Math.round(dyn.spacing * 100)} min={1} max={120} unit="%" onChange={v => set({ spacing: v / 100 })} accent={accent} />
          <BrushSlider label={t('layer_brush_sizejitter')}    value={Math.round(dyn.sizeJitter * 100)} min={0} max={100} unit="%" onChange={v => set({ sizeJitter: v / 100 })} accent={accent} />
          <BrushSlider label={t('layer_brush_opacityjitter')} value={Math.round(dyn.opacityJitter * 100)} min={0} max={100} unit="%" onChange={v => set({ opacityJitter: v / 100 })} accent={accent} />
          <BrushSlider label={t('layer_brush_scatter')}       value={Math.round(dyn.scatter * 100)} min={0} max={200} unit="%" onChange={v => set({ scatter: v / 100 })} accent={accent} />
          <BrushSlider label={t('layer_brush_angle')}         value={Math.round(dyn.angle)} min={0} max={180} unit="°" onChange={v => set({ angle: v })} accent={accent} />
          <BrushSlider label={t('layer_brush_roundness')}     value={Math.round(dyn.roundness * 100)} min={10} max={100} unit="%" onChange={v => set({ roundness: v / 100 })} accent={accent} />
          <BrushSlider label={t('layer_brush_stabilizer')}    value={stabilizer} min={0} max={100} unit="%" onChange={onSetStabilizer} accent={accent} />
          <div className="grid grid-cols-2 gap-2 pt-1">
            <Toggle on={dyn.pressureSize} onClick={() => set({ pressureSize: !dyn.pressureSize })} label={t('layer_pressure_size')} />
            <Toggle on={dyn.pressureOpacity} onClick={() => set({ pressureOpacity: !dyn.pressureOpacity })} label={t('layer_pressure_opacity')} />
          </div>
        </div>
      </div>
    </FloatingWindow>
  )
}

