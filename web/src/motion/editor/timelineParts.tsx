import { useState, useRef, useEffect, memo } from 'react'
import { Volume2, VolumeX, Trash2, ChevronDown, ChevronRight, Lock, Eye, Type } from 'lucide-react'
import { type VideoMedia, type VideoTrack, type VideoClip } from '../../api'
import { frameToTime, TRACK_COLORS } from './media'

export const ClipBlock = memo(function ClipBlock({
  clip, track, media, pxPerFrame, selected, onSelect, onDelete, onClipMouseDown, onClipContextMenu,
}: {
  clip:       VideoClip
  track:      VideoTrack
  media:      VideoMedia[]
  pxPerFrame: number
  selected:   boolean
  onSelect:   () => void
  onDelete:   () => void
  onClipMouseDown: (e: React.MouseEvent, clip: VideoClip, mode: 'move' | 'trim-l' | 'trim-r') => void
  onClipContextMenu: (e: React.MouseEvent, clip: VideoClip) => void
}) {
  const mediaItem = media.find(m => m.id === clip.mediaId)
  const color     = TRACK_COLORS[track.type] ?? '#6b7280'
  const width     = (clip.endFrame - clip.startFrame) * pxPerFrame
  const left      = clip.startFrame * pxPerFrame

  return (
    <div
      className="absolute top-1 bottom-1 rounded select-none overflow-hidden border transition-all"
      style={{
        left,
        width: Math.max(width, 4),
        background: color + (selected ? 'ee' : '88'),
        borderColor: selected ? color : color + '44',
        boxShadow: selected ? `0 0 0 2px ${color}` : 'none',
        cursor: 'grab',
      }}
      onMouseDown={(e) => { onSelect(); onClipMouseDown(e, clip, 'move') }}
      onContextMenu={(e) => { onSelect(); onClipContextMenu(e, clip) }}
    >
      <div className="flex items-center h-full px-2 gap-1 pointer-events-none">
        {clip.text && <Type size={10} className="text-white flex-shrink-0" />}
        <span className="text-[10px] text-white font-medium truncate">
          {clip.text ? (clip.text.content || 'Texte') : (mediaItem?.original_name ?? clip.id.slice(0, 8))}
        </span>
      </div>
      {/* Trim handles */}
      <div onMouseDown={(e) => { e.stopPropagation(); onSelect(); onClipMouseDown(e, clip, 'trim-l') }}
           className="absolute left-0 top-0 bottom-0 w-1.5" style={{ cursor: 'ew-resize', background: '#ffffff33' }} />
      <div onMouseDown={(e) => { e.stopPropagation(); onSelect(); onClipMouseDown(e, clip, 'trim-r') }}
           className="absolute right-0 top-0 bottom-0 w-1.5" style={{ cursor: 'ew-resize', background: '#ffffff33' }} />
      {selected && (
        <button
          className="absolute right-2.5 top-1/2 -translate-y-1/2 p-0.5 rounded bg-white/20 hover:bg-white/40 transition-colors"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => { e.stopPropagation(); onDelete() }}
        >
          <Trash2 size={10} className="text-white" />
        </button>
      )}
    </div>
  )
})

// ── Timeline Ruler ────────────────────────────────────────────────────────────

export function TimelineRuler({ fps, totalFrames, pxPerFrame, scrollLeft }: {
  fps:        number
  totalFrames: number
  pxPerFrame: number
  scrollLeft: number
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return

    const dpr = window.devicePixelRatio || 1
    const w   = canvas.offsetWidth
    const h   = canvas.offsetHeight
    canvas.width  = w * dpr
    canvas.height = h * dpr
    ctx.scale(dpr, dpr)

    ctx.clearRect(0, 0, w, h)
    ctx.fillStyle = '#1a1a1a'
    ctx.fillRect(0, 0, w, h)

    // Determine tick interval (try to show ~1 tick per 80px)
    const secInterval = Math.ceil(80 / (pxPerFrame * fps))
    const frameInterval = secInterval * fps

    ctx.fillStyle = '#9ca3af'
    ctx.font = '9px monospace'
    ctx.textAlign = 'center'

    const startFrame = Math.floor(scrollLeft / pxPerFrame)
    const endFrame   = Math.min(totalFrames, startFrame + Math.ceil(w / pxPerFrame) + frameInterval)

    for (let f = Math.floor(startFrame / frameInterval) * frameInterval; f <= endFrame; f += frameInterval) {
      const x = f * pxPerFrame - scrollLeft
      if (x < -10 || x > w + 10) continue

      ctx.strokeStyle = '#4b5563'
      ctx.lineWidth   = 1
      ctx.beginPath()
      ctx.moveTo(x, h - 8)
      ctx.lineTo(x, h)
      ctx.stroke()

      const label = frameToTime(f, fps)
      ctx.fillText(label, x, h - 10)
    }
  }, [fps, totalFrames, pxPerFrame, scrollLeft])

  return (
    <canvas
      ref={canvasRef}
      className="w-full h-full"
      style={{ display: 'block' }}
    />
  )
}

// ── Track Row ─────────────────────────────────────────────────────────────────

export function TrackRow({
  track, media, pxPerFrame, currentFrame, scrollLeft, onDeleteClip,
  selectedClipId, onSelectClip, onClipMouseDown, onClipContextMenu,
}: {
  track:          VideoTrack
  media:          VideoMedia[]
  pxPerFrame:     number
  currentFrame:   number
  scrollLeft:     number
  onDeleteClip:   (trackId: string, clipId: string) => void
  onClipMouseDown: (e: React.MouseEvent, clip: VideoClip, mode: 'move' | 'trim-l' | 'trim-r') => void
  onClipContextMenu: (e: React.MouseEvent, clip: VideoClip) => void
  selectedClipId: string | null
  onSelectClip:   (clipId: string | null) => void
}) {
  const [expanded, setExpanded] = useState(true)
  const trackH = expanded ? track.height || 48 : 28

  return (
    <div className="flex border-b border-border/30" style={{ height: trackH }}>
      {/* Track header */}
      <div className="w-48 flex-shrink-0 flex items-center gap-1 px-2 bg-surface-1 border-r border-border/30">
        <button onClick={() => setExpanded(v => !v)} className="text-text-tertiary hover:text-text-primary">
          {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        </button>
        <div className="w-2 h-2 rounded-full flex-shrink-0" style={{ background: TRACK_COLORS[track.type] ?? '#6b7280' }} />
        <span className="text-xs text-text-primary truncate flex-1">{track.name}</span>
        <div className="flex items-center gap-0.5 ml-1">
          {track.type === 'audio' && (
            <button className="p-0.5 hover:bg-surface-2 rounded text-text-tertiary hover:text-text-primary">
              {track.muted ? <VolumeX size={11} /> : <Volume2 size={11} />}
            </button>
          )}
          <button className="p-0.5 hover:bg-surface-2 rounded text-text-tertiary hover:text-text-primary">
            {track.locked ? <Lock size={11} /> : <Eye size={11} />}
          </button>
        </div>
      </div>

      {/* Clips area */}
      {expanded && (
        <div
          className="flex-1 relative overflow-hidden"
          style={{ background: '#111' }}
        >
          <div
            className="absolute inset-0"
            style={{ transform: `translateX(${-scrollLeft}px)` }}
          >
            {track.clips.map((clip) => (
              <ClipBlock
                key={clip.id}
                clip={clip}
                track={track}
                media={media}
                pxPerFrame={pxPerFrame}
                selected={selectedClipId === clip.id}
                onSelect={() => onSelectClip(clip.id)}
                onDelete={() => onDeleteClip(track.id, clip.id)}
                onClipMouseDown={onClipMouseDown}
                onClipContextMenu={onClipContextMenu}
              />
            ))}
          </div>
          {/* Playhead line */}
          <div
            className="absolute top-0 bottom-0 w-px pointer-events-none z-10"
            style={{
              left: currentFrame * pxPerFrame - scrollLeft,
              background: '#ef4444',
            }}
          />
        </div>
      )}
    </div>
  )
}

// ── Export Modal ──────────────────────────────────────────────────────────────
