import { C as SHELL_C, type PickerTool } from '../../ui'
import { type FillStyle, type PathPoint, type VectorPageData } from '../../api'
import { type Gradient, DEFAULT_GRADIENT } from '@ui'
import { uid } from '../../shared/uid'
import { Square, Squircle, Circle, Triangle, Diamond, Pentagon, Hexagon, Star, Sun, Flower, ArrowRight, ArrowLeftRight, Disc, ChartPie, Rainbow, Moon, Cog, Cloud, MessageCircle, Droplet, Heart, Shell, Plus } from 'lucide-react'

// ── Palette (shared Paintsharp theme + a `handle` alias for canvas selection handles) ──
export const C = { ...SHELL_C, handle: SHELL_C.accent }

// Map between Apex's FillStyle and the core @ui Gradient model.
export function apexFillToGradient(fill: FillStyle): Gradient {
  if (fill.type === 'radial-gradient') return { type: 'radial', angle: fill.angle ?? 0, stops: fill.stops }
  if (fill.type === 'linear-gradient') return { type: 'linear', angle: fill.angle, stops: fill.stops }
  return DEFAULT_GRADIENT
}
export function gradientToApexFill(g: Gradient): FillStyle {
  return g.type === 'radial'
    ? { type: 'radial-gradient', stops: g.stops, angle: g.angle }
    : { type: 'linear-gradient', stops: g.stops, angle: g.angle }
}

// ── Types ──────────────────────────────────────────────────────────────────────
export type Tool = 'select' | 'node' | 'rect' | 'ellipse' | 'line' | 'shape' | 'text' | 'hand' | 'pen' | 'pencil' | 'brush' | 'eyedropper' | 'zoom' | 'rotateview'

export interface CanvasState { zoom: number; panX: number; panY: number; rot?: number }

export interface PenProgress {
  points:   PathPoint[]
  dragging: boolean
  mousePos: { x: number; y: number } | null
}

export function newId() { return uid() }

// Trapezoid glyph (lucide has no trapezoid).
export function TrapezoidIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinejoin="round">
      <path d="M8 5 L16 5 L21 19 L3 19 Z" />
    </svg>
  )
}

// "No fill" glyph - circle crossed by a red diagonal (universal none/transparent).
export function NoFillIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="6.4" stroke="currentColor" strokeWidth="1.4" />
      <line x1="3.4" y1="12.6" x2="12.6" y2="3.4" stroke="#e5484d" strokeWidth="1.7" strokeLinecap="round" />
    </svg>
  )
}

// Shared "none" tool descriptor for the ColorPicker's left column (see PickerTool):
// used for both "no fill" and "no border" (the ⊘ glyph reads as none/transparent).
export function noneTool(label: string, active: boolean, onClick: () => void): PickerTool {
  return { id: 'none', title: label, active, icon: <NoFillIcon />, onClick }
}

// "None" swatch face - a white disc crossed by a red diagonal (Illustrator-style),
// shown in a tool-rail circle when its fill/stroke is set to none, replacing the
// colour. Purely visual (pointer-events: none) so the ColorField beneath stays clickable.
export function NoneSwatchFace({ style }: { style?: React.CSSProperties }) {
  return (
    <div className="absolute pointer-events-none"
         style={{ width: 32, height: 32, borderRadius: '50%', overflow: 'hidden', background: '#fff', ...style }}>
      <svg width="32" height="32" viewBox="0 0 32 32" aria-hidden="true">
        <line x1="5" y1="27" x2="27" y2="5" stroke="#e5484d" strokeWidth="2.6" strokeLinecap="round" />
      </svg>
    </div>
  )
}

// ── Grouped predefined-shape picker (Affinity-style flyout) ─────────────────────
// One toolbar button holds every predefined shape; its icon is the LAST shape
// picked (rectangle by default). `tool` routes to the native rect/ellipse tools
// or to the generic parametric 'shape' tool with preset metadata.
export interface ShapeEntry {
  id:      string
  icon:    React.ComponentType<{ size?: number }>
  nameKey: string
  tool:    'rect' | 'ellipse' | 'shape'
  cr?:     number                                   // rect preset: corner radius
  meta?:   Partial<import('../../api').PathElement>     // path preset: shape kind + params
  open?:   boolean                                  // open, stroke-only path (spiral)
}
export const SHAPES_MENU: ShapeEntry[] = [
  { id: 'rect',      icon: Square,         nameKey: 'apex_rectangle',       tool: 'rect' },
  { id: 'roundrect', icon: Squircle,       nameKey: 'apex_shape_roundrect', tool: 'rect', cr: 24 },
  { id: 'ellipse',   icon: Circle,         nameKey: 'apex_ellipse',         tool: 'ellipse' },
  { id: 'triangle',  icon: Triangle,       nameKey: 'apex_shape_triangle',  tool: 'shape', meta: { shape: 'polygon', sides: 3 } },
  { id: 'diamond',   icon: Diamond,        nameKey: 'apex_shape_diamond',   tool: 'shape', meta: { shape: 'polygon', sides: 4 } },
  { id: 'trapezoid', icon: TrapezoidIcon,  nameKey: 'apex_shape_trapezoid', tool: 'shape', meta: { shape: 'trapezoid' } },
  { id: 'pentagon',  icon: Pentagon,       nameKey: 'apex_shape_pentagon',  tool: 'shape', meta: { shape: 'polygon', sides: 5 } },
  { id: 'polygon',   icon: Hexagon,        nameKey: 'apex_polygon',         tool: 'shape', meta: { shape: 'polygon', sides: 6 } },
  { id: 'star',      icon: Star,           nameKey: 'apex_star',            tool: 'shape', meta: { shape: 'star', spikes: 5, innerRatio: 0.45 } },
  { id: 'burst',     icon: Sun,            nameKey: 'apex_shape_burst',     tool: 'shape', meta: { shape: 'star', spikes: 16, innerRatio: 0.75 } },
  { id: 'flower',    icon: Flower,         nameKey: 'apex_shape_flower',    tool: 'shape', meta: { shape: 'flower' } },
  { id: 'arrow',     icon: ArrowRight,     nameKey: 'apex_shape_arrow',     tool: 'shape', meta: { shape: 'arrow' } },
  { id: 'dblarrow',  icon: ArrowLeftRight, nameKey: 'apex_shape_dblarrow',  tool: 'shape', meta: { shape: 'dblarrow' } },
  { id: 'donut',     icon: Disc,           nameKey: 'apex_shape_donut',     tool: 'shape', meta: { shape: 'pie', params: { start: 0, sweep: 360, hole: 0.5 } } },
  { id: 'pie',       icon: ChartPie,       nameKey: 'apex_shape_pie',       tool: 'shape', meta: { shape: 'pie', params: { start: 0, sweep: 270, hole: 0 } } },
  { id: 'dome',      icon: Rainbow,        nameKey: 'apex_shape_dome',      tool: 'shape', meta: { shape: 'pie', params: { start: 270, sweep: 180, hole: 0 } } },
  { id: 'crescent',  icon: Moon,           nameKey: 'apex_shape_crescent',  tool: 'shape', meta: { shape: 'crescent' } },
  { id: 'gear',      icon: Cog,            nameKey: 'apex_shape_gear',      tool: 'shape', meta: { shape: 'gear' } },
  { id: 'cloud',     icon: Cloud,          nameKey: 'apex_shape_cloud',     tool: 'shape', meta: { shape: 'cloud' } },
  { id: 'bubble',    icon: MessageCircle,  nameKey: 'apex_shape_bubble',    tool: 'shape', meta: { shape: 'bubble' } },
  { id: 'drop',      icon: Droplet,        nameKey: 'apex_shape_drop',      tool: 'shape', meta: { shape: 'drop' } },
  { id: 'heart',     icon: Heart,          nameKey: 'apex_shape_heart',     tool: 'shape', meta: { shape: 'heart' } },
  { id: 'spiral',    icon: Shell,          nameKey: 'apex_shape_spiral',    tool: 'shape', meta: { shape: 'spiral' }, open: true },
  { id: 'cross',     icon: Plus,           nameKey: 'apex_shape_cross',     tool: 'shape', meta: { shape: 'cross' } },
]

// Canvas blend modes exposed in the properties panel (Illustrator-style set).
export const BLEND_MODES = [
  'source-over', 'multiply', 'screen', 'overlay', 'darken', 'lighten',
  'color-dodge', 'color-burn', 'soft-light', 'hard-light',
  'difference', 'exclusion', 'hue', 'saturation', 'color', 'luminosity',
] as const

// Measure a text element's bbox (shared offscreen canvas).
export let _measureCtx: CanvasRenderingContext2D | null = null
export function measureText(te: { text: string; fontSize: number; fontFamily: string; fontWeight: number; italic: boolean }): { w: number; h: number } {
  if (!_measureCtx) _measureCtx = document.createElement('canvas').getContext('2d')
  const lines = te.text.split('\n')
  const h = Math.max(1, lines.length) * te.fontSize * 1.25
  if (!_measureCtx) return { w: te.text.length * te.fontSize * 0.6, h }
  _measureCtx.font = `${te.italic ? 'italic ' : ''}${te.fontWeight} ${te.fontSize}px ${te.fontFamily}, sans-serif`
  const w = Math.max(1, ...lines.map(l => _measureCtx!.measureText(l).width))
  return { w, h }
}

export function makePage1(): VectorPageData {
  return {
    artboards: [{
      id: newId(), name: 'Artboard 1',
      x: 0, y: 0, width: 1920, height: 1080, background: 'white',
    }],
    elements: [],
    guides: [],
  }
}