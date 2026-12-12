// Keyframe editor: transport bar, graph editor, timeline rows and properties panel.
import { cn } from '@ui'
import { useRef, useEffect, memo } from 'react'
import { useTranslation } from 'react-i18next'
import { Play, Pause, SkipBack, SkipForward, ChevronLeft, ChevronRight, Repeat } from 'lucide-react'
import { type AnimLayer, type AnimProperty, type AnimKeyframe, type EasingDef } from '../../api'
import { Dropdown } from '@ui'
import { interpolateNum, interpolateStr } from './engine'

// ─────────────────────────────────────────────────────────────────────────────
// Easing presets
// ─────────────────────────────────────────────────────────────────────────────

export const EASING_PRESETS: Array<{ id: string; labelKey: string; preset: EasingDef }> = [
  { id: 'linear',     labelKey: 'keyframe_easing_linear',     preset: { type: 'cubic-bezier', cx1: 0.0,  cy1: 0.0,  cx2: 1.0,  cy2: 1.0 } },
  { id: 'ease',       labelKey: 'keyframe_easing_ease',       preset: { type: 'cubic-bezier', cx1: 0.25, cy1: 0.1,  cx2: 0.25, cy2: 1.0 } },
  { id: 'ease_in',    labelKey: 'keyframe_easing_ease_in',    preset: { type: 'cubic-bezier', cx1: 0.42, cy1: 0.0,  cx2: 1.0,  cy2: 1.0 } },
  { id: 'ease_out',   labelKey: 'keyframe_easing_ease_out',   preset: { type: 'cubic-bezier', cx1: 0.0,  cy1: 0.0,  cx2: 0.58, cy2: 1.0 } },
  { id: 'ease_inout', labelKey: 'keyframe_easing_ease_inout', preset: { type: 'cubic-bezier', cx1: 0.42, cy1: 0.0,  cx2: 0.58, cy2: 1.0 } },
  { id: 'back',       labelKey: 'keyframe_easing_back',       preset: { type: 'cubic-bezier', cx1: 0.34, cy1: 1.56, cx2: 0.64, cy2: 1.0 } },
  { id: 'hold',       labelKey: 'keyframe_easing_hold',       preset: { type: 'hold' } },
]

// ─────────────────────────────────────────────────────────────────────────────
// Property keys & labels
// ─────────────────────────────────────────────────────────────────────────────

export const PROP_KEYS: Array<{ key: keyof AnimLayer['properties']; labelKey: string; step: number; fmt: (v: number | string) => string }> = [
  { key: 'positionX',  labelKey: 'keyframe_prop_position_x', step: 1,    fmt: v => `${Number(v).toFixed(1)}` },
  { key: 'positionY',  labelKey: 'keyframe_prop_position_y', step: 1,    fmt: v => `${Number(v).toFixed(1)}` },
  { key: 'rotation',   labelKey: 'keyframe_prop_rotation',   step: 0.5,  fmt: v => `${Number(v).toFixed(1)}°` },
  { key: 'scaleX',     labelKey: 'keyframe_prop_scale_x',    step: 0.01, fmt: v => `${Number(v).toFixed(3)}` },
  { key: 'scaleY',     labelKey: 'keyframe_prop_scale_y',    step: 0.01, fmt: v => `${Number(v).toFixed(3)}` },
  { key: 'opacity',    labelKey: 'keyframe_prop_opacity',    step: 1,    fmt: v => `${Number(v).toFixed(0)}%` },
]

// ─────────────────────────────────────────────────────────────────────────────
// TransportBar
// ─────────────────────────────────────────────────────────────────────────────

export function TransportBar({
  frame, totalFrames, fps, isPlaying, looping,
  onFrameChange, onPlayPause, onFpsChange, onToggleLoop,
}: {
  frame: number; totalFrames: number; fps: number; isPlaying: boolean; looping: boolean
  onFrameChange: (f: number) => void
  onPlayPause: () => void
  onFpsChange: (fps: number) => void
  onToggleLoop: () => void
}) {
  const { t } = useTranslation('paintsharp')
  const curTime = (frame / fps).toFixed(2)
  const T = (totalFrames / fps).toFixed(2)
  return (
    <>
      {/* Transport */}
      <button onClick={() => onFrameChange(0)} className="text-[#9e9e9e] hover:text-white p-0.5">
        <SkipBack size={13} />
      </button>
      <button onClick={() => onFrameChange(Math.max(0, frame - 1))} className="text-[#9e9e9e] hover:text-white p-0.5">
        <ChevronLeft size={13} />
      </button>
      <button
        onClick={onPlayPause}
        className={cn(
          'w-7 h-6 flex items-center justify-center rounded transition-colors',
          isPlaying ? 'bg-[#e8824a] text-white' : 'bg-[#333] text-[#e0e0e0] hover:bg-[#444]'
        )}
      >
        {isPlaying ? <Pause size={13} /> : <Play size={13} />}
      </button>
      <button onClick={() => onFrameChange(Math.min(totalFrames - 1, frame + 1))} className="text-[#9e9e9e] hover:text-white p-0.5">
        <ChevronRight size={13} />
      </button>
      <button onClick={() => onFrameChange(totalFrames - 1)} className="text-[#9e9e9e] hover:text-white p-0.5">
        <SkipForward size={13} />
      </button>

      {/* Frame counter */}
      <div className="flex items-center gap-1 text-[11px] ml-1">
        <span className="text-[#7a7a7a]">{t('keyframe_frame_short')}</span>
        <input
          type="number" min={0} max={totalFrames - 1} value={frame}
          onChange={e => onFrameChange(Math.max(0, Math.min(totalFrames - 1, +e.target.value)))}
          className="w-12 h-5 text-center rounded text-[11px] border outline-none"
          style={{ background: '#2c2c2c', borderColor: '#3a3a3a', color: '#e0e0e0' }}
          onFocus={e => e.target.select()}
        />
        <span style={{ color: '#5a5a5a' }}>/ {totalFrames}</span>
        <span style={{ color: '#5a5a5a' }} className="mx-0.5">-</span>
        <span style={{ color: '#9e9e9e' }} className="font-mono">{curTime}s</span>
        <span style={{ color: '#5a5a5a' }}>/ {T}s</span>
      </div>

      {/* FPS */}
      <div className="flex items-center gap-1 ml-1">
        <span className="text-[10px]" style={{ color: '#7a7a7a' }}>FPS</span>
        <Dropdown
          variant="dark"
          value={String(fps)}
          onChange={v => onFpsChange(+v)}
          height={20}
          fontSize={10}
          options={[12, 15, 24, 25, 30, 60].map(f => ({ value: String(f), label: String(f) }))}
        />
      </div>

      <button onClick={onToggleLoop} title={t('keyframe_loop')} className="p-0.5" style={{ color: looping ? '#e8824a' : '#7a7a7a' }}>
        <Repeat size={13} />
      </button>
    </>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Graph editor
// ─────────────────────────────────────────────────────────────────────────────

export function GraphEditor({ kf, onApplyPreset }: {
  kf: AnimKeyframe<number> | null
  onApplyPreset: (preset: EasingDef) => void
}) {
  const { t } = useTranslation('paintsharp')
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')!
    const W = canvas.width, H = canvas.height

    ctx.fillStyle = '#161616'
    ctx.fillRect(0, 0, W, H)

    ctx.strokeStyle = '#2a2a2a'
    ctx.lineWidth   = 0.5
    for (let i = 1; i < 4; i++) {
      ctx.beginPath(); ctx.moveTo(i * W / 4, 0); ctx.lineTo(i * W / 4, H)
      ctx.moveTo(0, i * H / 4); ctx.lineTo(W, i * H / 4); ctx.stroke()
    }

    ctx.strokeStyle = '#2e2e2e'
    ctx.lineWidth   = 1
    ctx.beginPath(); ctx.moveTo(0, H); ctx.lineTo(W, 0); ctx.stroke()

    const easing: EasingDef = kf?.easing ?? { type: 'cubic-bezier', cx1: 0.42, cy1: 0, cx2: 0.58, cy2: 1 }
    const { cx1 = 0.42, cy1 = 0, cx2 = 0.58, cy2 = 1 } =
      easing.type === 'cubic-bezier' ? easing : { cx1: 0, cy1: 0, cx2: 1, cy2: 1 }

    ctx.strokeStyle = '#e8824a'
    ctx.lineWidth   = 2
    ctx.beginPath()
    ctx.moveTo(0, H)
    ctx.bezierCurveTo(cx1 * W, (1 - cy1) * H, cx2 * W, (1 - cy2) * H, W, 0)
    ctx.stroke()

    ;([[0, H], [W, 0]] as [number, number][]).forEach(([x, y]) => {
      ctx.beginPath(); ctx.arc(x, y, 3, 0, Math.PI * 2)
      ctx.fillStyle = '#fff'; ctx.strokeStyle = '#e8824a'; ctx.lineWidth = 1.5
      ctx.fill(); ctx.stroke()
    })

    const handles: [number, number][] = [[cx1 * W, (1 - cy1) * H], [cx2 * W, (1 - cy2) * H]]
    const anchors: [number, number][] = [[0, H], [W, 0]]
    handles.forEach(([hx, hy], i) => {
      ctx.beginPath(); ctx.moveTo(anchors[i][0], anchors[i][1]); ctx.lineTo(hx, hy)
      ctx.strokeStyle = '#555'; ctx.lineWidth = 1; ctx.stroke()
      ctx.beginPath(); ctx.arc(hx, hy, 4, 0, Math.PI * 2)
      ctx.fillStyle = '#e8824a'; ctx.fill()
    })
  }, [kf])

  return (
    <div className="border-t flex-shrink-0" style={{ borderColor: '#333', background: '#1a1a1a', height: 116 }}>
      <div className="flex items-center px-2 h-7 border-b gap-1" style={{ borderColor: '#2a2a2a' }}>
        <span className="text-[10px] mr-1" style={{ color: '#7a7a7a' }}>{t('keyframe_easing')}</span>
        {EASING_PRESETS.map(({ id, labelKey, preset }) => (
          <button key={id} onClick={() => onApplyPreset(preset)}
                  className="px-1.5 h-5 text-[10px] rounded transition-colors"
                  style={{ color: '#9e9e9e', background: 'transparent' }}
                  onMouseEnter={e => (e.currentTarget.style.background = '#333')}
                  onMouseLeave={e => (e.currentTarget.style.background = 'transparent')}>
            {t(labelKey)}
          </button>
        ))}
      </div>
      <div className="flex gap-2 p-2">
        <canvas ref={canvasRef} width={96} height={80}
                className="rounded border" style={{ borderColor: '#333' }} />
        <div className="flex flex-col gap-1 text-[10px]" style={{ color: '#7a7a7a' }}>
          {kf && <>
            <span>{t('keyframe_frame_label', { frame: kf.frame })}</span>
            <span>{t('keyframe_value_label', { value: typeof kf.value === 'number' ? kf.value.toFixed(2) : kf.value })}</span>
            <span style={{ color: '#5a5a5a' }}>
              {kf.easing.type === 'cubic-bezier'
                ? `bezier(${kf.easing.cx1.toFixed(2)}, ${kf.easing.cy1.toFixed(2)}, ${kf.easing.cx2.toFixed(2)}, ${kf.easing.cy2.toFixed(2)})`
                : kf.easing.type}
            </span>
          </>}
          {!kf && <span>{t('keyframe_select_keyframe')}</span>}
        </div>
      </div>
    </div>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Keyframe diamond
// ─────────────────────────────────────────────────────────────────────────────

export const KfDiamond = memo(function KfDiamond({
  kf, pxPerFrame, duration, isSelected, onSelect, onMove,
}: {
  kf: AnimKeyframe<number>; pxPerFrame: number; duration: number
  isSelected: boolean
  onSelect: (id: string, multi: boolean) => void
  onMove:   (id: string, frame: number) => void
}) {
  const { t } = useTranslation('paintsharp')
  const handleMouseDown = (e: React.MouseEvent) => {
    e.stopPropagation()
    onSelect(kf.id, e.ctrlKey || e.metaKey)
    const startX = e.clientX, startFrame = kf.frame
    const onMove_ = (ev: MouseEvent) => {
      const dx = ev.clientX - startX
      onMove(kf.id, Math.round(Math.max(0, Math.min(duration, startFrame + dx / pxPerFrame))))
    }
    const onUp = () => {
      document.removeEventListener('mousemove', onMove_)
      document.removeEventListener('mouseup', onUp)
    }
    document.addEventListener('mousemove', onMove_)
    document.addEventListener('mouseup', onUp)
  }

  return (
    <div
      onMouseDown={handleMouseDown}
      title={t('keyframe_diamond_tooltip', { frame: kf.frame, value: typeof kf.value === 'number' ? kf.value.toFixed(2) : kf.value })}
      className="absolute top-1/2 -translate-y-1/2 -translate-x-1/2 w-2.5 h-2.5 rotate-45 cursor-ew-resize"
      style={{
        left:            kf.frame * pxPerFrame,
        background:      isSelected ? '#fff' : '#e8824a',
        border:          `1px solid ${isSelected ? '#e8824a' : '#c0622e'}`,
        zIndex:          isSelected ? 10 : 5,
      }}
    />
  )
})

// ─────────────────────────────────────────────────────────────────────────────
// Timeline track (for one property)
// ─────────────────────────────────────────────────────────────────────────────

export function PropTrack({
  kfs, pxPerFrame, duration, selectedIds,
  onSelect, onMove,
}: {
  kfs: AnimKeyframe<number>[]
  pxPerFrame: number; duration: number
  selectedIds: Set<string>
  onSelect: (id: string, multi: boolean) => void
  onMove:   (id: string, frame: number) => void
}) {
  return (
    <div className="relative h-7 border-b" style={{ borderColor: '#2a2a2a' }}>
      <div className="absolute inset-0" style={{ background: '#1a1a1a' }} />
      {kfs.map(kf => (
        <KfDiamond
          key={kf.id}
          kf={kf}
          pxPerFrame={pxPerFrame}
          duration={duration}
          isSelected={selectedIds.has(kf.id)}
          onSelect={onSelect}
          onMove={onMove}
        />
      ))}
    </div>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Layer row in timeline
// ─────────────────────────────────────────────────────────────────────────────

export function LayerTrackRow({
  layer, pxPerFrame, duration, selectedKfIds, expanded,
  onSelect, onMove,
}: {
  layer: AnimLayer; pxPerFrame: number; duration: number
  selectedKfIds: Set<string>; expanded: boolean
  onSelect: (id: string, multi: boolean) => void
  onMove:   (id: string, frame: number) => void
}) {
  return (
    <>
      {/* Summary track */}
      <div className="relative h-8 border-b" style={{ borderColor: '#2a2a2a', background: '#1e1e1e' }}>
        {PROP_KEYS.map(({ key }) => {
          const prop = layer.properties[key] as AnimProperty<number> | undefined
          if (!prop) return null
          return prop.keyframes.map(kf => (
            <KfDiamond
              key={kf.id}
              kf={kf}
              pxPerFrame={pxPerFrame}
              duration={duration}
              isSelected={selectedKfIds.has(kf.id)}
              onSelect={onSelect}
              onMove={onMove}
            />
          ))
        })}
      </div>
      {/* Per-property tracks */}
      {expanded && PROP_KEYS.map(({ key }) => {
        const prop = layer.properties[key] as AnimProperty<number> | undefined
        if (!prop) return null
        return (
          <PropTrack
            key={key}
            kfs={prop.keyframes}
            pxPerFrame={pxPerFrame}
            duration={duration}
            selectedIds={selectedKfIds}
            onSelect={onSelect}
            onMove={onMove}
          />
        )
      })}
    </>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Timeline header (ruler)
// ─────────────────────────────────────────────────────────────────────────────

export function TimelineRuler({ duration, fps, pxPerFrame, scrollX, onScrub }: {
  duration: number; fps: number; pxPerFrame: number; scrollX: number
  onScrub: (frame: number) => void
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')!
    const W = canvas.width, H = canvas.height

    ctx.clearRect(0, 0, W, H)
    ctx.fillStyle = '#252525'
    ctx.fillRect(0, 0, W, H)

    const startFrame = Math.floor(scrollX / pxPerFrame)
    const endFrame   = Math.ceil((scrollX + W) / pxPerFrame)
    const step       = pxPerFrame < 3 ? fps * 5 : pxPerFrame < 8 ? fps : Math.ceil(fps / 6)

    ctx.fillStyle   = '#7a7a7a'
    ctx.strokeStyle = '#3a3a3a'
    ctx.lineWidth   = 0.5
    ctx.font        = '9px monospace'
    ctx.textBaseline = 'top'

    for (let f = startFrame; f <= endFrame; f++) {
      if (f % step !== 0) continue
      const x = f * pxPerFrame - scrollX
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, H); ctx.stroke()
      if (f % (step * 2) === 0 || step === 1) {
        ctx.fillText(fps > 0 ? `${(f / fps).toFixed(1)}s` : `${f}`, x + 2, 2)
      }
    }
  }, [duration, fps, pxPerFrame, scrollX])

  const handleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect()
    const x    = e.clientX - rect.left + scrollX
    onScrub(Math.round(Math.max(0, Math.min(duration - 1, x / pxPerFrame))))
  }

  return (
    <canvas
      ref={canvasRef}
      width={2000}
      height={24}
      className="cursor-col-resize"
      style={{ width: '100%', height: 24, display: 'block' }}
      onClick={handleClick}
    />
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Playhead
// ─────────────────────────────────────────────────────────────────────────────

export function Playhead({ frame, pxPerFrame, scrollX, height }: {
  frame: number; pxPerFrame: number; scrollX: number; height: number
}) {
  const left = frame * pxPerFrame - scrollX
  if (left < 0 || left > 4000) return null
  return (
    <div className="absolute top-0 pointer-events-none z-20" style={{ left, height }}>
      <div className="absolute top-0 left-1/2 -translate-x-px w-px h-full"
           style={{ background: '#e8824a', opacity: 0.85 }} />
    </div>
  )
}

// ─────────────────────────────────────────────────────────────────────────────
// Properties panel
// ─────────────────────────────────────────────────────────────────────────────

export function PropertiesPanel({
  layer, frame, onUpdateProp, onToggleKeyframe,
}: {
  layer: AnimLayer | null; frame: number
  onUpdateProp: (layerId: string, key: string, value: number) => void
  onToggleKeyframe: (layerId: string, key: string, frame: number, currentValue: number) => void
}) {
  const { t } = useTranslation('paintsharp')
  if (!layer) {
    return (
      <div className="flex items-center justify-center h-full text-[11px]" style={{ color: '#5a5a5a' }}>
        {t('keyframe_select_layer')}
      </div>
    )
  }

  return (
    <div className="overflow-y-auto h-full text-[11px]" style={{ color: '#e0e0e0' }}>
      <div className="px-3 py-2 border-b" style={{ borderColor: '#2a2a2a' }}>
        <p className="text-[10px] font-medium" style={{ color: '#9e9e9e' }}>{t('keyframe_layer_caps')}</p>
        <p className="truncate">{layer.name}</p>
      </div>
      <div className="px-2 py-2">
        <p className="text-[10px] mb-2 px-1" style={{ color: '#7a7a7a' }}>{t('keyframe_transform_caps')}</p>
        {PROP_KEYS.map(({ key, labelKey, step, fmt }) => {
          const prop = layer.properties[key] as AnimProperty<number> | undefined
          if (!prop) return null
          const currentVal = interpolateNum(prop, frame)
          const hasKf      = prop.keyframes.some(k => k.frame === frame)

          return (
            <div key={key} className="flex items-center h-7 px-1 gap-1 group hover:bg-[#2a2a2a] rounded">
              <span className="w-20 text-[10px] truncate flex-shrink-0" style={{ color: '#9e9e9e' }}>
                {t(labelKey)}
              </span>
              <input
                type="number"
                step={step}
                value={parseFloat(currentVal.toFixed(4))}
                onChange={e => onUpdateProp(layer.id, key, +e.target.value)}
                className="flex-1 min-w-0 h-5 text-right text-[10px] rounded border px-1 outline-none"
                style={{ background: '#2c2c2c', borderColor: '#3a3a3a', color: '#e0e0e0' }}
              />
              <span className="w-6 text-[10px] text-right flex-shrink-0" style={{ color: '#7a7a7a' }}>
                {fmt(currentVal).replace(/[\d.-]+/, '')}
              </span>
              <button
                onClick={() => onToggleKeyframe(layer.id, key, frame, currentVal)}
                title={hasKf ? t('keyframe_remove_keyframe') : t('keyframe_create_keyframe')}
                className="w-4 h-4 flex items-center justify-center flex-shrink-0 rounded"
                style={{ color: hasKf ? '#e8824a' : '#5a5a5a' }}
              >
                ◆
              </button>
            </div>
          )
        })}
        {layer.properties.fillColor && (
          <div className="flex items-center h-7 px-1 gap-1 mt-1">
            <span className="w-20 text-[10px] flex-shrink-0" style={{ color: '#9e9e9e' }}>{t('keyframe_color')}</span>
            <input
              type="color"
              value={interpolateStr(layer.properties.fillColor, frame)}
              onChange={() => { /* color keyframe editing: future */ }}
              className="w-8 h-5 rounded cursor-pointer border"
              style={{ borderColor: '#3a3a3a' }}
            />
          </div>
        )}
      </div>
    </div>
  )
}
