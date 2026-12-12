import { type FontData } from '../../api'
import type { FontFileFormat } from '../fontFormats'
import { C as SHELL_C } from '../../ui'

export const C = SHELL_C

export type Tool = 'select' | 'node' | 'pen' | 'pencil' | 'rect' | 'ellipse' | 'hand' | 'zoom'

export interface CanvasState { zoom: number; panX: number; panY: number }

export const range = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i)

// Export formats offered in the Fichier menu (kept local so the heavy
// fontFormats/opentype/fonteditor-core chunk stays lazy).
export const EXPORT_FORMATS: FontFileFormat[] = ['otf', 'ttf', 'woff', 'woff2', 'eot', 'svg']
export const IMPORT_ACCEPT = '.ttf,.otf,.woff,.woff2,.eot,.svg'

// Character set shown in the overview grid (FontForge-style template cells).
export const SECTIONS: { key: string; cps: number[] }[] = [
  { key: 'font_sec_upper',  cps: range(65, 90) },
  { key: 'font_sec_lower',  cps: range(97, 122) },
  { key: 'font_sec_digits', cps: range(48, 57) },
  { key: 'font_sec_punct',  cps: [
    ...range(32, 47), ...range(58, 64), ...range(91, 96), ...range(123, 126),
    0xA1, 0xBF, 0xAB, 0xBB, 0x2018, 0x2019, 0x201C, 0x201D, 0x2013, 0x2014, 0x2026, 0x20AC,
  ] },
  { key: 'font_sec_accents', cps: [
    ...range(0xC0, 0xFF).filter(c => c !== 0xD7 && c !== 0xF7), 0x152, 0x153,
  ] },
]

export function cloneFont(f: FontData): FontData { return JSON.parse(JSON.stringify(f)) as FontData }

export function charLabel(cp: number): string {
  return cp === 32 ? '␣' : String.fromCodePoint(cp)
}

// ── Vertical metric guides (draggable on the canvas) ────────────────────────────
export type MetricKey = 'ascender' | 'capHeight' | 'xHeight' | 'descender'
export const METRIC_KEYS: MetricKey[] = ['ascender', 'capHeight', 'xHeight', 'descender']
export const METRIC_LABELS: Record<MetricKey, string> = {
  ascender:  'font_ascender',
  capHeight: 'font_capheight',
  xHeight:   'font_xheight',
  descender: 'font_descender',
}

/** Keeps the guides consistently ordered: descender < 0 < xHeight < capHeight < ascender. */
export function clampMetric(f: FontData, key: MetricKey, v: number): number {
  switch (key) {
    case 'ascender':  return Math.max(f.capHeight + 10, v)
    case 'capHeight': return Math.min(f.ascender - 10, Math.max(f.xHeight + 10, v))
    case 'xHeight':   return Math.min(f.capHeight - 10, Math.max(10, v))
    case 'descender': return Math.min(-10, v)
  }
}

// ── Drag state ──────────────────────────────────────────────────────────────────
export type DragState =
  | { type: 'pan'; sx: number; sy: number; orig: CanvasState }
  | { type: 'pen-handle'; index: number; start: [number, number] }
  | { type: 'advance'; origJson: string }
  | { type: 'metric'; key: MetricKey; origJson: string }
  | { type: 'move-points'; start: [number, number]; origJson: string }
  | { type: 'move-contours'; start: [number, number]; origJson: string }
  | { type: 'handle'; ci: number; pi: number; side: 'hIn' | 'hOut'; mirrored: boolean; origJson: string }
  | { type: 'shape'; x0: number; y0: number }
  | { type: 'marquee'; x0: number; y0: number }
  | { type: 'pencil' }

